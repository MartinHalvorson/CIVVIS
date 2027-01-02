#!/usr/bin/env python3
"""The evidence floor: which of a reselection's flips a publication makes."""

from __future__ import annotations

import json
import math
import tempfile
import unittest
from pathlib import Path

import evidence_floor as floor

SE = 0.5


def row(tag: str, z: float, cost: float = 0.0) -> dict:
    return {"tag": tag, "win_delta_pp": z * SE, "win_se_pp": SE,
            "compute_cost_pct": cost, "compute_cost_se_pct": 0.1}


def report(readings: dict[str, float], star: dict[str, float] | None = None,
           cost: dict[str, float] | None = None, games: int = floor.WINDOW_GAMES) -> dict:
    """One report that alone fills the window, each gene at the z it is given."""
    return {
        "games": games,
        "genes": [row(tag, z, (cost or {}).get(tag, 0.0)) for tag, z in readings.items()],
        "genes_by_mask": {floor.NORTH_STAR_MASK: {"genes": [row(t, z) for t, z in (star or {}).items()]}},
    }


#: Genes that ship and read nothing, so that a flip is a small part of a genome.
STEADY = {f"steady-{n}" for n in range(30)}


def decide(prior, proposed, reports, families=(), held_off=(), live_only=()):
    """`floor.decide` on a genome that also holds `STEADY`, which is left out of the answer."""
    genome, why = floor.decide(set(prior) | STEADY, set(proposed) | STEADY, reports,
                               [list(f) for f in families], frozenset(held_off), frozenset(live_only))
    return genome - STEADY, why


class Floor(unittest.TestCase):
    def test_only_a_resolved_flip_is_made(self):
        read = report({"helps": 2.1, "maybe": 1.9, "hurts": -2.1, "noise": -1.9, "steady": 0.0})
        genome, why = decide({"hurts", "noise", "steady"}, {"helps", "maybe", "steady"}, [read])
        self.assertEqual(genome, {"helps", "noise", "steady"})
        self.assertEqual((why["on"], why["off"], why["kept"]), (["helps"], ["hurts"], ["noise"]))
        self.assertEqual((why["proposed_on"], why["proposed_off"]), (2, 2))

    def test_a_gene_the_reselection_leaves_alone_is_left_alone(self):
        genome, _ = decide({"on"}, {"on"}, [report({"on": -5.0, "off": 5.0})])
        self.assertEqual(genome, {"on"})

    def test_the_window_pools_reports_and_the_errors_shrink(self):
        # z 1.3 three times over is z 2.25 together.
        self.assertEqual(decide(set(), {"g"}, [report({"g": 1.3}, games=5_000)] * 3)[0], {"g"})
        self.assertEqual(decide(set(), {"g"}, [report({"g": 1.3}, games=5_000)])[0], set())

    def test_the_window_is_three_reports_or_as_many_as_reach_its_games(self):
        big, small = report({}), report({}, games=floor.WINDOW_GAMES // 20)
        self.assertEqual(len(floor.window_of([big] * 5)), 3)
        self.assertEqual(len(floor.window_of([small] * 30)), 20)
        self.assertEqual(len(floor.window_of([small] * 2)), 2)

    def test_published_reports_come_in_the_order_they_were_played(self):
        # A batch played on the 19th and published on the 22nd is older than
        # one played on the 21st; a screen that is not a batch is not evidence.
        with tempfile.TemporaryDirectory() as made:
            folder = Path(made)
            for name, games, contract in (
                    ("2026-12-22-standard-continuous-60000-total-seats-20261219T080154Z-85fc", 1, "now"),
                    ("2026-12-21-standard-continuous-60000-total-seats-20261221T080154Z-4c1b", 2, "now"),
                    ("2026-12-22-standard-continuous-60000-total-seats-20261222T080154Z-0a0a", 3, "before"),
                    ("2026-12-23-swap-rotation-noharm", 4, "now")):
                (folder / f"{name}.json").write_text(
                    json.dumps({"games": games, "profile": {"player_contract": contract}}), encoding="utf-8")
            found = floor.published_reports(folder, {"profile": {"player_contract": "now"}})
            self.assertEqual([read["games"] for read in found], [2, 1])

    def test_score_share_says_most_while_a_gene_is_new(self):
        # Three points of win against none in the share.
        new, seasoned = (floor.together((3.0, se), (0.0, se / 7.0))[0] for se in (0.35, 0.05))
        self.assertLess(new, 1.0)
        self.assertGreater(seasoned, 2.7)
        # However well the share is read, it leaves its gap to the win effect.
        self.assertGreater(floor.together((0.0, 5.0), (0.0, 1e-6))[1], 0.99 * floor.SHARE_GAP_PP)

    def test_a_flip_wins_do_not_resolve_can_be_resolved_with_the_share(self):
        read = report({"up": 1.4, "split": -2.1, "alone": -2.1})
        shares = {"up": 0.4, "split": 0.1}
        for gene in read["genes"]:
            if gene["tag"] in shares:
                gene.update(share_delta_pp=shares[gene["tag"]], share_se_pp=0.05)
        genome, why = decide({"split", "alone"}, {"up"}, [read])
        self.assertEqual(genome, {"up", "split"})
        self.assertEqual((why["on"], why["off"]), (["up"], ["alone"]))

    def test_a_version_gives_way_only_to_a_resolved_sibling(self):
        family = [("g", "g-2")]
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 1.0, "g-2": 2.5})], family)[0], {"g-2"})
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 1.0, "g-2": 1.5})], family)[0], {"g"})
        # Where both clear, only one resolved to be better takes the place.
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 5.0, "g-2": 6.0})], family)[0], {"g"})
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 5.0, "g-2": 9.0})], family)[0], {"g-2"})

    def test_compute_is_charged_before_the_tests(self):
        # 4% of compute a seat costs one point of win: z 3 becomes z 1.
        self.assertEqual(decide(set(), {"g"}, [report({"g": 3.0}, cost={"g": 4.0})])[0], set())
        self.assertEqual(decide(set(), {"g"}, [report({"g": 3.0})])[0], {"g"})

    def test_a_dear_gene_that_does_not_pay_is_ripped_out_two_at_a_time(self):
        genes = {name: -1.0 - n / 10 for n, name in enumerate(("a", "b", "c"))}
        genome, why = decide(genes, genes, [report(genes, cost=dict.fromkeys(genes, 3.0))])
        self.assertEqual((genome, why["ripped"]), ({"a"}, ["c", "b"]))
        cheap = decide(genes, genes, [report(genes, cost=dict.fromkeys(genes, 0.9))])[0]
        self.assertEqual(cheap, set(genes))

    def test_the_north_star_games_hold_a_flip_either_way(self):
        read = report({"up": 3.0, "down": -3.0}, star={"up": -2.5, "down": 2.5})
        genome, why = decide({"down"}, {"up"}, [read])
        self.assertEqual((genome, why["held_star"], why["kept_star"]), ({"down"}, ["up"], ["down"]))

    def test_an_incumbent_harmful_in_the_north_star_games_goes(self):
        read = report({"a": 0.0, "b": 0.0, "paid": 2.5}, star={"a": -3.5, "b": -2.9, "paid": -3.5})
        genome, why = decide({"a", "b", "paid"}, {"a", "b", "paid"}, [read])
        self.assertEqual((genome, why["star_off"]), ({"b", "paid"}, ["a"]))

    def test_one_publication_keeps_most_of_what_ships(self):
        harmful = {f"g{n}" for n in range(10)}
        read = report({tag: -2.5 - int(tag[1:]) / 10 for tag in harmful})
        # 40 genes ship and all ten that hurt would go: three may, the worst.
        genome, why = decide(harmful, set(), [read])
        self.assertEqual(why["off"], ["g7", "g8", "g9"])
        self.assertEqual(genome, harmful - {"g7", "g8", "g9"})
        self.assertEqual(len(why["guarded"]), 7)
        self.assertIn("kept 7 gene(s) on this time", floor.note(why))

    def test_the_guard_never_turns_a_gene_on(self):
        harmful = {f"g{n}" for n in range(10)}
        read = report({**dict.fromkeys(harmful, -2.5), "played-once": 1.9})
        genome, why = decide(harmful, {"played-once"}, [read])
        self.assertNotIn("played-once", genome)
        self.assertEqual(why["on"], [])

    def test_a_held_off_gene_stays_off_whatever_it_reads(self):
        genome, why = decide(set(), {"g"}, [report({"g": 9.0})], held_off={"g"})
        self.assertEqual((genome, why["proposed_on"]), (set(), 0))

    def test_a_gene_only_the_live_game_acts_on_stays_as_it_ships(self):
        """Its readings are chance, whatever they are: resolved, dear, or
        harmful in the north-star games."""
        read = report({"off": 9.0, "on": -9.0, "sim": -9.0}, star={"on": -9.0}, cost={"on": 5.0})
        for proposed in ({"off"}, {"on", "sim"}, set()):
            with self.subTest(proposed=proposed):
                genome, why = decide({"on", "sim"}, proposed, [read], live_only={"off", "on"})
                self.assertEqual(genome - {"sim"}, {"on"})
                self.assertNotIn("on", why["off"] + why["ripped"] + why["star_off"])

    def test_a_measured_version_still_takes_a_live_only_ones_place(self):
        genome, _ = decide({"g"}, {"g-2"}, [report({"g": 0.0, "g-2": 3.0})], families=[["g", "g-2"]], live_only={"g"})
        self.assertEqual(genome, {"g-2"})

    def test_the_note_names_every_flip(self):
        _, why = decide({"hurts"}, {"helps"}, [report({"helps": 2.5, "hurts": -2.5})])
        said = floor.note(why)
        for words in ("proposed +1/-1", f"{floor.WINDOW_GAMES:,} games", floor.NOTE_READING, floor.NOTE_FORM, "On: helps (z +2.50).", "Off: hurts (z -2.50)."):
            self.assertIn(words, said)
        self.assertNotIn("on this time", said.split("No drastic change")[1])

    def test_table_mix_starts_its_own_contract_epoch_and_canonicalizes_terms(self):
        self.assertEqual(floor.table_mix_of({}), "")
        self.assertEqual(floor.table_mix_of({"table_mix": ""}), "")
        self.assertEqual(floor.table_mix_of({"table_mix": " standard:30 , cpl:70 , "}), "cpl:70,standard:30")
        self.assertEqual(floor.contract_of({}), floor.contract_of({"native_competitions": False}))
        self.assertNotEqual(floor.contract_of({}), floor.contract_of({"native_competitions": True}))
        base = {"player_contract": "observed-player-v1", "target_mix": "civvis,score", "native_competitions": True}
        self.assertNotEqual(floor.contract_of(base), floor.contract_of({**base, "table_mix": "cpl:70,standard:30"}))
        self.assertEqual(
            floor.contract_of({**base, "table_mix": "cpl:70,standard:30"}),
            floor.contract_of({**base, "table_mix": "standard:30, cpl:70"}),
        )
        with tempfile.TemporaryDirectory() as made:
            folder = Path(made)
            for name, games, mix, contested in (
                    ("2026-12-27-standard-continuous-60000-total-seats-20261227T080000Z-0000", 10_000, "", False),
                    ("2026-12-28-standard-continuous-60000-total-seats-20261228T080000Z-1111", 10_000, "", True),
                    ("2026-12-30-standard-continuous-88000-total-seats-20261230T080000Z-2222", 10_000, "standard:30, cpl:70", True),
                    ("2027-01-01-standard-continuous-88000-total-seats-20270101T080000Z-3333", 10_000, "cpl:70,standard:30", True)):
                profile = {**base, "native_competitions": contested}
                if mix:
                    profile["table_mix"] = mix
                (folder / f"{name}.json").write_text(
                    json.dumps({"games": games, "profile": profile}), encoding="utf-8")
            like = {"profile": {**base, "table_mix": "cpl:70,standard:30"}}
            found = list(floor.published_reports(folder, like))
            self.assertEqual(len(found), 2)
            # Standard-table mask readers may span `table_mix` cuts while still checking the other three legs.
            self.assertEqual(len(list(floor.published_reports(folder, like, same_table_mix=False))), 3)

    def test_adjusted_ols_readings_remove_sibling_cannibalization_with_clean_fallbacks(self):
        # Marginal win_delta_pp is negative from incumbent cannibalization, while joint-OLS adjusted_pp clears.
        cannibalized = {
            "games": floor.WINDOW_GAMES,
            "genes": [
                {"tag": "g", "win_delta_pp": 0.90, "win_se_pp": 0.10, "adjusted_pp": 0.15, "adjusted_se_pp": 0.11},
                {"tag": "g-2", "win_delta_pp": -0.25, "win_se_pp": 0.12, "adjusted_pp": 0.36, "adjusted_se_pp": 0.12},
            ],
        }
        self.assertEqual(decide({"g"}, {"g-2"}, [cannibalized], [("g", "g-2")])[0], {"g-2"})
        # Zero adjusted_pp is preserved (never skipped as falsy), and missing adjusted_se_pp falls back to win_se_pp.
        self.assertEqual(
            floor.row_reading({"adjusted_pp": 0.0, "adjusted_se_pp": None, "win_delta_pp": 5.0, "win_se_pp": 0.4}, floor.WIN_FIELDS),
            (0.0, 0.4),
        )
        self.assertEqual(
            floor.row_reading({"adjusted_pp": 0.8, "adjusted_se_pp": 0.0, "win_se_pp": 0.25}, floor.WIN_FIELDS),
            (0.8, 0.25),
        )
        self.assertIsNone(
            floor.row_reading({"adjusted_pp": 0.8, "adjusted_se_pp": 0.0, "win_se_pp": -0.1}, floor.WIN_FIELDS)
        )
        self.assertEqual(
            floor.row_reading({"adjusted_pp": None, "win_delta_pp": -0.6, "win_se_pp": 0.3}, floor.WIN_FIELDS),
            (-0.6, 0.3),
        )
        # North-star mask rows carry marginal contrasts only and fall back cleanly; adjusted_pp overrides when present.
        masked = report({"up": 3.0}, star={"up": -2.5})
        self.assertEqual(decide(set(), {"up"}, [masked])[1]["held_star"], ["up"])
        masked["genes_by_mask"][floor.NORTH_STAR_MASK]["genes"][0].update(adjusted_pp=0.5, adjusted_se_pp=0.5)
        self.assertEqual(decide(set(), {"up"}, [masked])[0], {"up"})

    def test_finish_placement_supersedes_score_share_bloat_and_scales_partial_windows(self):
        # Fast-victory gene: wins lean positive (z +1.70), score share is negative, finish placement is strong.
        legacy = {
            "games": floor.WINDOW_GAMES,
            "genes": [{
                "tag": "rush", "adjusted_pp": 0.34, "adjusted_se_pp": 0.20,
                "share_delta_pp": -0.12, "share_se_pp": 0.02,
            }],
        }
        self.assertEqual(decide(set(), {"rush"}, [legacy])[0], set())
        modern = json.loads(json.dumps(legacy))
        modern["genes"][0].update(adjusted_finish_pp=1.20, adjusted_finish_se_pp=0.22)
        self.assertEqual(decide(set(), {"rush"}, [modern])[0], {"rush"})
        # Fallback to marginal finish_delta_pp / finish_se_pp when adjusted_finish_pp is absent.
        marginal_finish = json.loads(json.dumps(legacy))
        marginal_finish["genes"][0].update(finish_delta_pp=1.20, finish_se_pp=0.22)
        self.assertEqual(decide(set(), {"rush"}, [marginal_finish])[0], {"rush"})
        # Structural gap floor holds even as finish SE approaches zero, and finite finish SE uses scaled**2.
        self.assertGreater(
            floor.together((0.0, 5.0), (0.0, 1e-6), floor.WIN_PER_FINISH, floor.FINISH_GAP_PP, floor.FINISH_CORRELATION)[1],
            0.99 * floor.FINISH_GAP_PP,
        )
        eff_fin, se_fin = floor.together((0.40, 0.20), (1.00, 0.40), 0.5, 0.15, 0.55)
        w_expected = (0.04 - 0.55 * 0.20 * 0.20) / (0.04 + (0.04 + 0.0225) - 2.0 * 0.55 * 0.20 * 0.20)
        self.assertAlmostEqual(eff_fin, (1.0 - w_expected) * 0.40 + w_expected * 0.50, places=9)
        self.assertAlmostEqual(
            se_fin,
            math.sqrt((1.0 - w_expected) ** 2 * 0.04 + w_expected ** 2 * 0.0625 + 2.0 * w_expected * (1.0 - w_expected) * 0.022),
            places=9,
        )
        # Transition window: 3 legacy reports + 1 modern finish report scales win-finish correlation by 1/sqrt(4) = 0.5.
        w_row = {"tag": "g", "adjusted_pp": 0.4, "adjusted_se_pp": 0.5}
        f_row = {**w_row, "adjusted_finish_pp": 0.8, "adjusted_finish_se_pp": 0.5}
        mixed = [{"games": 10_000, "genes": [f_row]}] + [{"games": 10_000, "genes": [dict(w_row)]} for _ in range(3)]
        win_pool = floor.preferred_readings(mixed, floor.WIN_FIELDS)
        fin_pool = floor.preferred_readings(mixed, floor.FINISH_FIELDS)
        corr = floor.finish_correlations(mixed, win_pool, fin_pool)
        self.assertAlmostEqual(corr["g"], floor.FINISH_CORRELATION * 0.5, places=6)
        full = [{"games": 10_000, "genes": [f_row]}]
        self.assertAlmostEqual(
            floor.finish_correlations(full, floor.preferred_readings(full, floor.WIN_FIELDS),
                                      floor.preferred_readings(full, floor.FINISH_FIELDS))["g"],
            floor.FINISH_CORRELATION, places=6,
        )

    def test_shared_off_sibling_se_unlocks_superior_v2_without_noise_oscillation(self):
        # 88,000 seats: g (39,600 on), g-2 (26,400 on), shared off = 22,000.
        # Raw hypot(0.11, 0.12) = 0.1628 pp would block +0.12 pp improvement; true head-to-head SE is 0.1042 pp.
        def family_report(v1_pp: float, v2_pp: float, v1_tag: str = "g", v2_tag: str = "g-2") -> dict:
            return {
                "games": floor.WINDOW_GAMES,
                "genes": [
                    {"tag": v1_tag, "n_on": 39_600, "n_off": 48_400, "adjusted_pp": v1_pp, "adjusted_se_pp": 0.11},
                    {"tag": v2_tag, "n_on": 26_400, "n_off": 61_600, "adjusted_pp": v2_pp, "adjusted_se_pp": 0.12},
                ],
            }

        self.assertEqual(decide({"g"}, {"g-2"}, [family_report(0.40, 0.52)], [("g", "g-2")])[0], {"g-2"})
        self.assertEqual(decide({"g"}, {"g-2"}, [family_report(0.40, 0.49)], [("g", "g-2")])[0], {"g"})
        # Symmetric key lookup when the shipping tag sorts after the challenger, and exact 1.0 * sibling_se boundary.
        self.assertEqual(decide({"g-2"}, {"g"}, [family_report(0.52, 0.40)], [("g", "g-2")])[0], {"g"})
        self.assertEqual(decide({"g-2"}, {"g"}, [family_report(0.49, 0.40)], [("g", "g-2")])[0], {"g-2"})
        exact_edge = {
            "games": floor.WINDOW_GAMES,
            "genes": [
                {"tag": "g", "adjusted_pp": 2.0, "adjusted_se_pp": 0.75},
                {"tag": "g-2", "adjusted_pp": 3.25, "adjusted_se_pp": 1.0},
            ],
        }
        self.assertEqual(decide({"g"}, {"g-2"}, [exact_edge], [("g", "g-2")])[0], {"g-2"})
        # Degenerate seat counts in earlier families must continue to later valid families without breaking.
        multi_family = {
            "games": floor.WINDOW_GAMES,
            "genes": [
                {"tag": "solo", "n_on": 10, "n_off": 10, "adjusted_pp": 0.4, "adjusted_se_pp": 0.1},
                {"tag": "no-off", "n_on": 1, "n_off": 1, "adjusted_pp": 0.40, "adjusted_se_pp": 0.11},
                {"tag": "no-off-2", "n_on": 1, "n_off": 1, "adjusted_pp": 0.52, "adjusted_se_pp": 0.12},
                {"tag": "bad-seats", "n_on": 0, "n_off": 5, "adjusted_pp": 0.4, "adjusted_se_pp": 0.1},
                {"tag": "bad-seats-2", "n_on": 2, "n_off": 3, "adjusted_pp": 0.5, "adjusted_se_pp": 0.1},
                {"tag": "half-counts", "n_on": 2, "adjusted_pp": 0.4, "adjusted_se_pp": 0.1},
                {"tag": "half-counts-2", "n_on": 2, "n_off": 3, "adjusted_pp": 0.5, "adjusted_se_pp": 0.1},
                {"tag": "min-seats", "n_on": 1, "n_off": 3, "adjusted_pp": 0.40, "adjusted_se_pp": 0.12},
                {"tag": "min-seats-2", "n_on": 2, "n_off": 2, "adjusted_pp": 0.54, "adjusted_se_pp": 0.12},
            ],
        }
        families = [
            ["solo", "solo-2"], ["no-off", "no-off-2"], ["bad-seats", "bad-seats-2"],
            ["half-counts", "half-counts-2"], ["min-seats", "min-seats-2"],
        ]
        win_pool = floor.preferred_readings([multi_family], floor.WIN_FIELDS)
        corrs = floor.sibling_correlations([multi_family], win_pool, families)
        self.assertEqual(set(corrs), {("min-seats", "min-seats-2")})
        self.assertAlmostEqual(corrs[("min-seats", "min-seats-2")], 1.0 / math.sqrt(2.0 * 1.5), places=9)
        self.assertEqual(decide({"no-off"}, {"no-off-2"}, [multi_family], families)[0], {"no-off"})
        self.assertEqual(decide({"min-seats"}, {"min-seats-2"}, [multi_family], families)[0], {"min-seats-2"})

    def test_propose_debiases_stage1_across_draw_rates_cannibalization_and_hysteresis(self):
        # p=0.05 challenger with cannibalized marginal win_delta_pp=-0.30 and adjusted_pp=+0.22 (+4.125 > +3)
        # beats hysteresis-held v1 (-0.05 -> -0.9375 >= -3).
        batch1 = {
            "seats": 88_000,
            "genes": [
                {"tag": "fam", "n_on": 39_600, "n_off": 48_400, "win_delta_pp": 0.25, "adjusted_pp": -0.05},
                {"tag": "fam-3", "n_on": 4_400, "n_off": 83_600, "win_delta_pp": -0.30, "adjusted_pp": 0.22},
                {"tag": "exact-on-bar", "adjusted_pp": 0.16},
                {"tag": "above-on-bar", "adjusted_pp": 0.161},
                {"tag": "exact-off-bar", "adjusted_pp": -0.16},
                {"tag": "below-off-bar", "adjusted_pp": -0.161},
                {"tag": "zero-adj", "adjusted_pp": 0.0, "win_delta_pp": 1.0},
                {"tag": "fallback-marg", "adjusted_pp": None, "win_delta_pp": 0.20},
                {"tag": "tie", "adjusted_pp": 0.30},
                {"tag": "tie-2", "adjusted_pp": 0.30},
            ],
        }
        all_tags = [
            "fam", "fam-3", "exact-on-bar", "above-on-bar", "exact-off-bar", "below-off-bar",
            "zero-adj", "fallback-marg", "unpriced-on", "unpriced-off", "tie", "tie-2",
        ]
        fams = [["fam", "fam-3"], ["tie", "tie-2"]]
        prior = {"fam", "exact-off-bar", "below-off-bar", "unpriced-on"}
        chosen = floor.propose([batch1], all_tags, fams, prior)
        self.assertEqual(
            chosen,
            {"fam-3", "above-on-bar", "exact-off-bar", "fallback-marg", "unpriced-on", "tie-2"},
        )
        # Seat weighting across up to 3 batches; missing/zero-seat batches and the 4th batch are ignored, while 1-seat works.
        b_small = {"seats": 20_000, "genes": [{"tag": "g", "adjusted_pp": 0.50}]}
        b_large = {"seats": 80_000, "genes": [{"tag": "g", "adjusted_pp": 0.05}]}
        b_zero = {"seats": 0, "genes": [{"tag": "g", "adjusted_pp": 9.0}]}
        b_empty = {"genes": [{"tag": "g", "adjusted_pp": 9.0}]}
        b_one = {"seats": 1, "genes": [{"tag": "one-seat", "adjusted_pp": 0.50}]}
        b_fourth = {"seats": 999_000, "genes": [{"tag": "g", "adjusted_pp": 9.0}]}
        # Weighted over [b_small, b_large]: (20k*0.50 + 80k*0.05)/100k = 0.14 pp -> 18.75*0.14 = 2.625 <= 3.0.
        self.assertEqual(floor.propose([b_zero, b_small, b_large], ["g"], [], set()), set())
        self.assertEqual(floor.propose([b_empty, b_zero, b_one], ["g", "one-seat"], [], set()), {"one-seat"})
        self.assertEqual(floor.propose([b_small, b_large, b_large, b_fourth], ["g"], [], set()), set())
        # Family with different qualifying averages picks the higher average even if it is v1.
        b_v1_leads = {"seats": 50_000, "genes": [{"tag": "tie", "adjusted_pp": 0.40}, {"tag": "tie-2", "adjusted_pp": 0.25}]}
        self.assertEqual(floor.propose([b_v1_leads], ["tie", "tie-2"], [["tie", "tie-2"]], set()), {"tie"})


if __name__ == "__main__":
    unittest.main()

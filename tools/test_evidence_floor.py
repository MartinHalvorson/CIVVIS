#!/usr/bin/env python3
"""The evidence floor: which of a reselection's flips a publication makes."""

from __future__ import annotations

import unittest

import evidence_floor as floor

SE = 0.5


def row(tag: str, z: float, cost: float = 0.0) -> dict:
    return {"tag": tag, "win_delta_pp": z * SE, "win_se_pp": SE,
            "compute_cost_pct": cost, "compute_cost_se_pct": 0.1}


def report(readings: dict[str, float], star: dict[str, float] | None = None,
           cost: dict[str, float] | None = None, games: int = 15_000) -> dict:
    """One report that alone fills the window, each gene at the z it is given."""
    return {
        "games": games,
        "genes": [row(tag, z, (cost or {}).get(tag, 0.0)) for tag, z in readings.items()],
        "genes_by_mask": {floor.NORTH_STAR_MASK: {"genes": [row(t, z) for t, z in (star or {}).items()]}},
    }


def decide(prior, proposed, reports, families=(), played=None, held_off=()):
    registered = {gene["tag"] for r in reports for gene in r["genes"]} | set(prior) | set(proposed)
    return floor.decide(set(prior), set(proposed), reports, [list(f) for f in families], registered,
                        None if played is None else set(played), frozenset(held_off))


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
        big, small = report({}, games=10_000), report({}, games=1_000)
        self.assertEqual(len(floor.window_of([big] * 5)), 3)
        self.assertEqual(len(floor.window_of([small] * 20)), 15)
        self.assertEqual(len(floor.window_of([small] * 2)), 2)

    def test_a_version_gives_way_only_to_a_resolved_sibling(self):
        family = [("g", "g-2")]
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 1.0, "g-2": 2.5})], family)[0], {"g-2"})
        self.assertEqual(decide({"g"}, {"g-2"}, [report({"g": 1.0, "g-2": 1.5})], family)[0], {"g"})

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

    def test_the_genome_the_batch_played_mostly_ships(self):
        played = {f"g{n}" for n in range(10)}
        read = report({tag: -2.5 - int(tag[1:]) / 10 for tag in played})
        genome, why = decide(played, set(), [read], played=played)
        self.assertEqual(genome, played)
        self.assertEqual(len(why["guarded"]), 10)
        # What ships today is kept before what does not, whatever each reads.
        read = report({tag: 0.0 for tag in played} | {"g0": -2.5, "g1": 1.9})
        genome, why = decide(played - {"g1"}, played - {"g0", "g1"}, [read], played=played)
        self.assertEqual(genome, played)
        self.assertEqual(why["guarded"], ["g0", "g1"])

    def test_a_held_off_gene_stays_off_whatever_it_reads(self):
        genome, why = decide(set(), {"g"}, [report({"g": 9.0})], played={"g"}, held_off={"g"})
        self.assertEqual((genome, why["proposed_on"]), (set(), 0))

    def test_the_note_names_every_flip(self):
        _, why = decide({"hurts"}, {"helps"}, [report({"helps": 2.5, "hurts": -2.5})])
        said = floor.note(why)
        for words in ("proposed +1/-1", "15,000 games", "On: helps (z +2.50).", "Off: hurts (z -2.50)."):
            self.assertIn(words, said)
        self.assertNotIn("Played-genome guard", said)


if __name__ == "__main__":
    unittest.main()

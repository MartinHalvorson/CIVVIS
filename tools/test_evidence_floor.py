#!/usr/bin/env python3
"""The evidence floor: which of a reselection's flips a publication makes."""

from __future__ import annotations

import json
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


if __name__ == "__main__":
    unittest.main()

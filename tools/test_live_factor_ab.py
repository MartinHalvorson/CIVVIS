import unittest

from tools import live_factor_ab as L


def row(tag, forced, won, lane="science", off=("VICTORY_DIPLOMATIC",), duel=False, kind="victory", **extra):
    return {
        "tag": tag, "difficulty": "DIFFICULTY_DEITY", "map_size": "MAPSIZE_DUEL" if duel else "MAPSIZE_SMALL",
        "forced": list(forced), "victory_target": lane, "victories_off": list(off),
        "outcome": {"kind": kind, "won": won}, **extra,
    }


def ladder(n=40, day="20261207"):
    """n games on one day: `arm` on the even ones (wins 3 in 4 of them, the odd
    ones 1 in 4), `twin` always beside `arm`, `lane-gene` on every religious
    seat and no science one, `base` on all."""
    rows = []
    for i in range(n):
        on = i % 2 == 0
        lane = "religious" if i % 4 in (0, 1) else "science"
        forced = ["base"] + (["arm", "twin"] if on else []) + (["lane-gene"] if lane == "religious" else [])
        won = (i % 8 < 6) if on else (i % 8 == 1)
        rows.append(row(f"civvis-t11-{day}T{i:02d}0000Z", forced, won, lane=lane,
                        cities_at_60=6 if on else 4, combat={"cities_lost": 1 if on else 2},
                        economy_marks={"100": {"science": 60 if on else 50}}))
    return rows


class LiveFactorTest(unittest.TestCase):
    def test_an_arm_is_found_with_its_twin_and_read_inside_the_lanes(self):
        found = L.games(ladder())
        factors = {name: (genes, keys) for name, genes, keys in L.factors(found, 0.2, 0.8)}
        self.assertEqual(factors["arm"][0], ["arm", "twin"])
        self.assertNotIn("twin", factors)
        read = L.compare(found, factors["arm"][1])
        self.assertEqual((read["games_on"], read["games_off"]), (20, 20))
        self.assertGreater(read["diff"], 0.3)
        self.assertGreater(read["z"], 2)
        self.assertAlmostEqual(read["cities60"], 2.0)
        self.assertAlmostEqual(read["lost"], -1.0)
        self.assertAlmostEqual(read["science100"], 10.0)

    def test_a_lane_gene_has_no_off_games_inside_its_lane(self):
        found = L.games(ladder())
        keys = frozenset(g.key for g in found if "lane-gene" in g.forced)
        self.assertEqual(L.compare(found, keys)["games_on"], 0)

    def test_a_gene_armed_mid_window_is_not_a_factor(self):
        rows = ladder()
        for i, r in enumerate(rows):
            if i >= 20:
                r["forced"].append("armed-late")
        names = [name for name, _, _ in L.factors(L.games(rows), 0.2, 0.8)]
        self.assertNotIn("armed-late", names)
        names = [name for name, _, _ in L.factors(L.games(rows), 0.2, 0.8, wanted=("armed-late",))]
        self.assertIn("armed-late", names)

    def test_the_day_keeps_an_arming_date_out_of_the_read(self):
        rows = [row(f"civvis-t11-20261201T{i:02d}0000Z", ["base"], False) for i in range(10)]
        rows += [row(f"civvis-t11-20261202T{i:02d}0000Z", ["base", "new"], True) for i in range(10)]
        found = L.games(rows)
        self.assertEqual(L.compare(found, frozenset(g.key for g in found if "new" in g.forced))["games_on"], 0)

    def test_a_stratum_needs_games_on_and_off(self):
        rows = [row(f"civvis-t11-20261207T{i:02d}0000Z", ["base", "hedge"], True) for i in range(9)]
        rows += [row("civvis-t11-20261207T200000Z", ["base"], False), row("civvis-t11-20261207T210000Z", ["base"], False)]
        found = L.games(rows)
        keys = frozenset(g.key for g in found if "hedge" in g.forced)
        self.assertEqual(L.compare(found, keys)["games_on"], 0)
        self.assertEqual(L.compare(found, keys, min_cell=1)["games_on"], 9)

    def test_a_continuation_folds_into_its_game_and_keeps_the_first_deal(self):
        rows = [
            row("civvis-t11-20261207T010000Z", ["base", "arm"], False, kind="defeat"),
            row("civvis-t11-20261207T010000Z-cont1", ["base"], True),
            row("civvis-t11-20261207T020000Z", ["base"], False, kind="abandoned"),
            row("civvis-t11-20261207T030000Z", ["base"], False, duel=True),
        ]
        found = L.games(rows, map_kind="6p")
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0].forced, frozenset({"base", "arm"}))
        self.assertTrue(found[0].won)
        self.assertEqual(found[0].series, "civvis-t11")

    def test_the_window_counts_back_from_the_newest_game(self):
        rows = [row("civvis-t11-20261120T000000Z", ["base"], False), row("civvis-t11-20261207T000000Z", ["base"], False)]
        found = L.games(rows)
        self.assertEqual(len(L.window(found, 7, None)), 1)
        self.assertEqual(len(L.window(found, None, "20261101")), 2)

    def test_the_report_names_the_factor_and_drops_the_lane_gene(self):
        lines = L.report(L.games(ladder()), 0.2, 0.8)
        self.assertTrue(any(line.startswith("arm (+1)") for line in lines), lines)
        self.assertFalse(any(line.startswith("lane-gene") for line in lines), lines)


if __name__ == "__main__":
    unittest.main()

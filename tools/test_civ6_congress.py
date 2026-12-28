"""The World Congress of a small database, read our way and written back."""

import json
import unittest

import civ6_congress as congress
import civ6_fidelity as fidelity


def tables(resolutions, *effects):
    """``effects``: resolution, side, effect type, arguments, and whether another
    modifier hands it to the target."""
    made = {name: {} for name in (
        "Resolutions", "ResolutionEffects", "Modifiers", "ModifierArguments", "DynamicModifiers",
    )}
    for name, eras in resolutions.items():
        made["Resolutions"][(f"WC_RES_{name}",)] = {
            "ResolutionType": f"WC_RES_{name}", "EarliestEra": eras[0], "LatestEra": eras[1],
        }

    def modifier(name, what, arguments):
        made["Modifiers"][(name,)] = {"ModifierId": name, "ModifierType": f"TYPE_{what}"}
        made["DynamicModifiers"][(f"TYPE_{what}",)] = {"EffectType": f"EFFECT_{what}"}
        for key, value in arguments.items():
            made["ModifierArguments"][(name, key)] = {"Value": value}

    for i, (resolution, side, what, arguments, *handed) in enumerate(effects):
        name = f"M{i}"
        modifier(name, what, arguments)
        if handed:
            modifier(f"HANDS_{i}", "ATTACH", {handed[0]: name})
            name = f"HANDS_{i}"
        made["ResolutionEffects"][(i,)] = {
            "ResolutionType": f"WC_RES_{resolution}", "WhichEffect": side, "ModifierId": name,
        }
    return made


class TheRows(unittest.TestCase):
    def test_eras_and_amounts(self):
        rows = congress.project(tables(
            {"MILITARY_ADVISORY": (None, "ERA_ATOMIC"), "TRADE_TREATY": ("ERA_MEDIEVAL", None)},
            # The shipped debuff names its modifier in `Amount`.
            ("MILITARY_ADVISORY", "1", "ADJUST_PLAYER_STRENGTH_MODIFIER", {"Amount": "5"},
             "ModifierId"),
            ("MILITARY_ADVISORY", "2", "ADJUST_PLAYER_STRENGTH_MODIFIER", {"Amount": "-5"},
             "Amount"),
            ("TRADE_TREATY", "1", "ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS",
             {"Amount": "4", "YieldType": "YIELD_GOLD"}, "ModifierId"),
            ("TRADE_TREATY", "2", "TRADE_ROUTE_DISABLE",
             {"Domestic": "0", "InternationalMajors": "1", "InternationalMinors": "0"}),
        ))
        advisory, trade = rows["military_advisory"], rows["trade_policy"]
        self.assertEqual((advisory["from_era"], advisory["to_era"]), (congress.OPEN, 6))
        self.assertEqual((advisory["a/combat_strength"], advisory["b/combat_strength"]), (5, -5))
        self.assertEqual((trade["from_era"], trade["to_era"]), (2, congress.OPEN))
        self.assertEqual((trade["a/guest_route_gold"], trade["b/embargo"]), (4, True))
        self.assertEqual((trade["a/in_code"], trade["b/in_code"]), ("", ""))

    def test_the_shipped_files_say_true_where_the_database_has_1(self):
        def rows(yes, no):
            return congress.project(tables(
                {"TRADE_TREATY": (None, None)},
                ("TRADE_TREATY", "2", "TRADE_ROUTE_DISABLE",
                 {"Domestic": no, "InternationalMajors": yes, "InternationalMinors": no}),
            ))
        self.assertEqual(rows("true", "false"), rows("1", "0"))

    def test_what_has_no_field_is_said_in_words(self):
        def said(what, arguments):
            row = congress.project(tables({"LUXURY": (None, None)}, ("LUXURY", "1", what, arguments)))
            return row["luxury_policy"]["a/in_code"]

        self.assertEqual(said("ADJUST_PLAYER_NO_CAP_RESOURCE", {}), "ADJUST_PLAYER_NO_CAP_RESOURCE")
        # Known effects in another way: Food for a route, one kind of district.
        self.assertEqual(
            said("ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS", {"Amount": "4", "YieldType": "YIELD_FOOD"}),
            "ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS Amount=4 YieldType=YIELD_FOOD",
        )
        self.assertEqual(
            said("ADJUST_PLOT_PURCHASE_COST", {"Amount": "-50", "DistrictType": "X"}),
            "ADJUST_PLOT_PURCHASE_COST Amount=-50 DistrictType=X",
        )


class OurFile(unittest.TestCase):
    def test_a_change_goes_in_and_a_nothing_comes_out(self):
        entry = {"to_era": 5, "b": {"embargo": True}}
        for path, value in (
            ("to_era", congress.OPEN), ("from_era", 3), ("a/tile_price_pct", -50),
            ("b/embargo", False),
        ):
            self.assertTrue(congress.write(entry, path, value))
        self.assertEqual(entry, {"from_era": 3, "a": {"tile_price_pct": -50}})
        self.assertFalse(congress.write(entry, "a/in_code", "ADJUST_CITY_GROWTH Amount=20"))

    def test_every_side_the_engine_plays_is_a_resolution_of_ours(self):
        parameters = json.loads((fidelity.REPO / "data/parameters.json").read_text("utf-8"))
        rows = congress.ours(parameters["world_congress"])
        self.assertEqual(len(rows), 19)
        self.assertLessEqual({key.split("/")[0] for key in congress.IN_CODE}, rows.keys())
        # A field that `blank` does not know would never be compared.
        fields = congress.blank().keys() | {"from_era", "to_era"}
        for name, row in rows.items():
            self.assertEqual(row.keys(), fields, name)
            for side in "ab":
                says = any(row[f"{side}/{field}"] for field in (
                    key.split("/")[1] for key in congress.blank() if key.startswith(side)
                ))
                self.assertTrue(says, f"{name}/{side} does nothing")


if __name__ == "__main__":
    unittest.main()

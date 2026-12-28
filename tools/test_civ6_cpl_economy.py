"""Verify Expanded economic rules against the host's activated database."""

import os
import sqlite3
import unittest
from pathlib import Path


@unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private host game")
class ExpandedEconomy(unittest.TestCase):
    def setUp(self):
        uri = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve().as_uri()
        self.db = sqlite3.connect(uri + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(self.db.close)

    def modifier(self, name, owner=None, **arguments):
        if owner:
            self.assertIn(("TRAIT_" + owner,), list(self.db.execute(
                "SELECT TraitType FROM TraitModifiers WHERE ModifierId=?", (name,))), name)
        row = self.db.execute("""
            SELECT ModifierType, OwnerRequirementSetId, SubjectRequirementSetId
            FROM Modifiers WHERE ModifierId=?""", (name,)).fetchone()
        self.assertIsNotNone(row, name)
        actual = dict(self.db.execute(
            "SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (name,)))
        self.assertEqual(actual, {k: str(v) for k, v in arguments.items()}, name)
        return row

    def conditions(self, group):
        return {value for value, in self.db.execute("""
            SELECT Value FROM RequirementSetRequirements
            JOIN RequirementArguments USING (RequirementId) WHERE RequirementSetId=?""", (group,))}

    def test_arena_and_gold_bands(self):
        taino = "LEADER_CVS_ANACAONA_UA"
        self.modifier("BBG_ANACAONA_ARENA_GIVE_GREAT_WORK_SLOT", taino, Amount=2,
                      BuildingType="BUILDING_ARENA", GreatWorkSlotType="GREATWORKSLOT_WRITING")
        for band, host, threshold, bonus in [
            ("HAPPY", "HAPPY", 3, 5), ("ECSTATIC", "ECSTATIC", 5, 10), ("EUPHORIC", "UNHAPPY", 8, 15)
        ]:
            happiness = "HAPPINESS_" + host
            self.assertEqual(self.db.execute(
                "SELECT MinimumAmenityScore FROM Happinesses WHERE HappinessType=?", (happiness,)
            ).fetchone(), (threshold,))
            self.modifier("BBG_TAINO_GOLD_" + band, taino,
                          HappinessType=happiness, YieldType="YIELD_GOLD", Amount=bonus)

    def test_basilikoi_requires_both_halves(self):
        trait = "LEADER_JFD_CABEIRI_MYSTERIES"
        science = self.modifier("BBG_SCIENCE_POP_OLYMPIA", trait, Amount=0.5, YieldType="YIELD_SCIENCE")
        envoy = "BBG_BASILIKOI_AWARD_1_ENVOY_MODIFIER"
        giver = self.modifier("BBG_BASILIKOI_AWARD_1_ENVOY_GIVER", trait, ModifierId=envoy)
        self.assertEqual(science[2], giver[2])
        self.assertEqual(self.conditions(science[2]), {"DISTRICT_HOLY_SITE", "BUILDING_BASILIKOI_PAIDES"})
        self.assertEqual(self.modifier(envoy, Amount=1)[0], "MODIFIER_PLAYER_GRANT_INFLUENCE_TOKEN")

    def test_teotihuacan_stacks_one_and_two_for_both_route_types(self):
        owner = "CIVILIZATION_LIME_TEO_MEN_BECOME_GODS"
        point = self.modifier("BBG_ENCLAVE_GRANT_GOVERNOR_POINT", owner, Delta=1)
        self.assertEqual(self.conditions(point[2]), {"DISTRICT_LIME_TEO_TOLLAN"})
        for kind, yield_type in [
            ("CULTURAL", "CULTURE"), ("INDUSTRIAL", "PRODUCTION"), ("MILITARISTIC", "PRODUCTION"),
            ("RELIGIOUS", "FOOD"), ("SCIENTIFIC", "SCIENCE"), ("TRADE", "GOLD"),
        ]:
            minor = "LEADER_MINOR_CIV_" + kind
            for internal, route in [("INTERNAL", "DOMESTIC"), ("INTERNATIONAL", "INTERNATIONAL")]:
                for n, number in [(1, "ONE"), (2, "TWO")]:
                    name = f"BBG_{internal}_{minor}_{number}"
                    row = self.modifier(name, owner, Amount=n * (3 if kind == "TRADE" else 1),
                                        YieldType="YIELD_" + yield_type)
                    self.assertEqual(row[0], "MODIFIER_PLAYER_ADJUST_TRADE_ROUTE_YIELD_FOR_" + route)
                    self.assertEqual(self.conditions(row[1]), {str(n), minor})

    def test_trading_and_reefs(self):
        for key, value, amount in [("PROD", "PRODUCTION", 0.5), ("GOLD", "GOLD", 2)]:
            row = self.modifier("BBG_AHIRAM_TRADEROUTE_LUXURY_" + key,
                                "LEADER_LIME_PHOE_AHIRAM_MERCHANT_PRINCES",
                                Amount=amount, YieldType="YIELD_" + value)
            self.assertTrue(row[0].endswith("_PER_LOCAL_LUXURY_RESOURCE_FOR_INTERNATIONAL"))
        self.assertEqual(self.modifier(
            "SUK_HUSUNI_KUBWA_HARBOR_TRADE_SLOT", "LEADER_SUK_HUSUNI_KUBWA", Amount=1
        )[2], "SUK_SWAHILI_DISTRICT_HARBOR_ADJACENT_TO_WONDER")
        self.assertEqual(self.modifier(
            "TRAIT_SUK_SWAHILI_REEF_PRODUCTION", "CIVILIZATION_SUK_CORAL_CONSTRUCTION",
            YieldType="YIELD_PRODUCTION", Amount=1
        )[2], "BBG_REEF_UNIMPROVED_SAILING_REQSET")

    def test_mines_and_national_education(self):
        row = self.modifier("GAUL_MINE_CULTURE", "LEADER_SUK_GALLIC_WAR",
                            Amount=1, YieldType="YIELD_CULTURE")
        self.assertEqual(self.conditions(row[1]), {"TECH_BRONZE_WORKING"})
        self.assertEqual(self.conditions(row[2]), {"IMPROVEMENT_MINE"})
        for modifier, leader in [("GAUL_MINE_CULTURE_BOMB", "AMBIORIX"), ("GAUL_MINE_CULTURE", "SUK_GALLIC_WAR")]:
            self.assertEqual(list(self.db.execute(
                "SELECT TraitType FROM TraitModifiers WHERE ModifierId=?", (modifier,)
            )), [("TRAIT_LEADER_" + leader,)])
        for effect in ["FOOD", "CULTURE_BARRACKS", "SCIENCE_ARMORY", "PRODUCTION_MILITARY_ACADEMY"]:
            row = self.modifier("BBG_ENCAMPMENT_ADJACENT_" + effect,
                                "LEADER_JFD_NATIONAL_EDUCATION", Amount=1,
                                YieldType="YIELD_" + effect.split("_")[0])
            self.assertTrue(row[2], effect)

    def test_capital_and_district_types(self):
        prefix = "MODIFIER_MER_THERESIAN_REFORMS_DISTRICT_"
        family = "LEADER_MER_THERESIAN_REFORM"
        rows = self.db.execute("SELECT ModifierId FROM TraitModifiers WHERE TraitType=? AND ModifierId LIKE ?",
                               ("TRAIT_" + family, prefix + "%"))
        self.assertEqual({name for name, in rows}, {prefix + key + "_HOUSING" for key in [
            "AERODROME", "CAMPUS", "COMMERCIAL_HUB", "ENCAMPMENT", "ENTERTAINMENT_COMPLEX",
            "HARBOR", "HOLY_SITE", "INDUSTRIAL_ZONE", "SPACEPORT", "THEATER", "WATER_ENTERTAINMENT_COMPLEX"
        ]})
        district = prefix + "CAMPUS_HOUSING"
        row = self.modifier(district, family, ModifierId=district + "_ATTACH")
        capital = "REQSET_MER_THERESIAN_CHECK_CAPITAL_HAS_DISTRICT_CAMPUS"
        self.assertEqual(self.conditions(row[1]), {"COLLECTION_PLAYER_CITIES", "1", capital})
        for group, inverse in [(capital, 0), (row[2], 1)]:
            self.assertEqual(self.conditions(group), {"BUILDING_PALACE", "DISTRICT_CAMPUS"})
            self.assertEqual(self.db.execute("""
                SELECT Inverse FROM RequirementSetRequirements JOIN Requirements USING (RequirementId)
                WHERE RequirementSetId=? AND RequirementType='REQUIREMENT_CITY_HAS_BUILDING'""",
                (group,)).fetchone(), (inverse,))
        self.modifier(district + "_ATTACH", Amount=1)
        self.modifier("MODIFIER_MER_CROWNLANDS_GOVERNOR_ATTACH", family, ModifierId="MODIFIER_MER_CROWNLANDS_GOVERNOR")
        self.modifier("MODIFIER_MER_CROWNLANDS_GOVERNOR", Amount=1)

    def test_tibetan_mountains_and_governors(self):
        owner = "CIVILIZATION_SUK_DHARMA_KINGS"
        self.modifier("SUK_DHARMA_KINGS_ADJUST_CITY_FAITH_PER_GOVERNOR_TITLE_MODIFIER",
                      owner, Amount=5, YieldType="YIELD_FAITH")
        for district, kind in [("CITY_CENTER", "FOOD"), ("CAMPUS", "SCIENCE"), ("HARBOR", "GOLD"),
                               ("COMMERCIAL_HUB", "GOLD"), ("HOLY_SITE", "FAITH"),
                               ("INDUSTRIAL_ZONE", "PRODUCTION"), ("THEATER", "CULTURE")]:
            name = f"SUK_DHARMA_KINGS_DISTRICT_{district}_YIELD_{kind}"
            self.modifier(name, owner, ModifierId=name + "_MODIFIER")
            row = self.modifier(name + "_MODIFIER", Amount=2 if kind == "FOOD" else 1, YieldType="YIELD_" + kind)
            self.assertEqual(row[2], "SUK_DHARMA_KINGS_MOUNTAIN_NEAR_DISTRICT_REQUIREMENTS")


if __name__ == "__main__":
    unittest.main()

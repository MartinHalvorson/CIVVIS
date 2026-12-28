"""Check city-state rewards through their actual attachments in the private Premier DB."""

import json
import os
import sqlite3
import unittest
from pathlib import Path


DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
class CityRewards(unittest.TestCase):
    def setUp(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        self.db = sqlite3.connect(uri, uri=True)
        self.addCleanup(self.db.close)

    def rewards(self, name):
        """Follow the suzerain's trait, excluding unused or AI-only rows."""
        rows = self.db.execute("""
            SELECT child.ModifierId, child.ModifierType, child.SubjectRequirementSetId
            FROM TraitModifiers JOIN Modifiers parent USING(ModifierId)
            JOIN ModifierArguments link USING(ModifierId)
            JOIN Modifiers child ON child.ModifierId=link.Value
            WHERE TraitType=? AND parent.SubjectRequirementSetId='PLAYER_IS_SUZERAIN'
              AND parent.ModifierType='MODIFIER_ALL_PLAYERS_ATTACH_MODIFIER' AND link.Name='ModifierId'
        """, (f"MINOR_CIV_{name}_TRAIT",))
        for modifier, kind, group in rows:
            args = self.db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (modifier,))
            yield kind, group, dict(args)

    def requirements(self, group):
        rows = self.db.execute("""
            SELECT RequirementType, Value FROM RequirementSetRequirements
            JOIN Requirements USING(RequirementId) LEFT JOIN RequirementArguments USING(RequirementId)
            WHERE RequirementSetId=? AND Inverse=0
        """, (group,))
        return set(rows)

    def test_auckland_both_tiers_require_an_improvement(self):
        coast = {("REQUIREMENT_PLOT_TERRAIN_TYPE_MATCHES", "TERRAIN_COAST"),
                 ("REQUIREMENT_PLOT_HAS_ANY_IMPROVEMENT", None)}
        industrial = {("REQUIREMENT_PLAYER_ERA_AT_LEAST", "ERA_INDUSTRIAL")}
        tiers = []
        for kind, group, args in self.rewards("AUCKLAND"):
            self.assertEqual(kind, "MODIFIER_PLAYER_ADJUST_PLOT_YIELD")
            self.assertEqual(args, {"Amount": "1", "YieldType": "YIELD_PRODUCTION"})
            match, = self.db.execute("SELECT RequirementSetType FROM RequirementSets WHERE RequirementSetId=?",
                                     (group,))
            self.assertEqual(match[0], "REQUIREMENTSET_TEST_ALL")
            tiers.append(self.requirements(group))
        self.assertCountEqual(tiers, [coast, coast | industrial])

    def test_cardiff_harbor_building_yields_and_power(self):
        buildings = {"BUILDING_LIGHTHOUSE", "BUILDING_SHIPYARD", "BUILDING_SEAPORT"}
        yields = []
        power = []
        for kind, group, args in self.rewards("CARDIFF"):
            if kind == "MODIFIER_PLAYER_CITIES_ADJUST_FREE_POWER":
                self.assertEqual(args["Amount"], "2")
                requirement, = self.requirements(group)
                self.assertEqual(requirement[0], "REQUIREMENT_CITY_HAS_BUILDING")
                power.append(requirement[1])
            else:
                self.assertEqual(kind, "MODIFIER_PLAYER_CITIES_ADJUST_BUILDING_YIELD_CHANGE")
                self.assertEqual(args["Amount"], "1")
                yields.append((args["BuildingType"], args["YieldType"]))
        self.assertCountEqual(power, buildings)
        self.assertCountEqual(yields, [(b, y) for b in buildings for y in ("YIELD_PRODUCTION", "YIELD_GOLD")])

    def test_ayutthaya_uses_the_league_ability_for_buildings_only(self):
        abilities = json.loads((ROOT / "mods/better-balanced-game/abilities.json").read_text())
        percent = abilities["minor_civ_ayutthaya_culture_complete_building"]
        self.assertEqual(percent, 15)
        self.assertEqual(list(self.rewards("AYUTTHAYA")), [
            ("MODIFIER_PLAYER_CITIES_GRANT_YIELD_PER_BUILDING_COST", None,
             {"BuildingProductionPercent": str(percent), "IncludeWonder": "0", "YieldType": "YIELD_CULTURE"})])

    def test_nalanda_unlock_is_a_trait_but_the_technology_belongs_to_the_game(self):
        self.assertEqual(list(self.rewards("NALANDA")), [
            ("MODIFIER_PLAYER_ADJUST_VALID_IMPROVEMENT", None, {"ImprovementType": "IMPROVEMENT_MAHAVIHARA"})])
        grant, = self.db.execute("""
            SELECT child.OwnerRequirementSetId, child.Permanent, child.RunOnce, amount.Value
            FROM GameModifiers JOIN Modifiers parent USING(ModifierId)
            JOIN ModifierArguments link USING(ModifierId)
            JOIN Modifiers child ON child.ModifierId=link.Value
            JOIN ModifierArguments amount ON amount.ModifierId=child.ModifierId
            WHERE parent.ModifierType='MODIFIER_ALL_PLAYERS_ATTACH_MODIFIER'
              AND parent.ModifierId='MINOR_CIV_NALANDA_MAHAVIHARA' AND link.Name='ModifierId'
              AND child.ModifierType='MODIFIER_PLAYER_GRANT_RANDOM_TECHNOLOGY' AND amount.Name='Amount'
        """)
        self.assertEqual(grant[1:], (1, 1, "1"))
        self.assertEqual(self.requirements(grant[0]), {
            ("REQUIREMENT_PLAYER_HAS_IMPROVEMENT", "IMPROVEMENT_MAHAVIHARA")})


if __name__ == "__main__":
    unittest.main()

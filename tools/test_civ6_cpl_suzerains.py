"""Check the city-state roster and attached BBG bonuses in the private game database."""
import json
import os
from pathlib import Path
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


@unittest.skipUnless(DATABASE, "requires the compiled private league database")
class CityStates(unittest.TestCase):
    def setUp(self):
        uri = Path(DATABASE).resolve().as_uri()
        self.db = sqlite3.connect(uri + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(self.db.close)

    def test_all_48_shipped_names_are_in_the_actual_pool(self):
        renamed = {"ANTIOCH": "Venice", "BABYLON": "Anshan", "JAKARTA": "Bandar Brunei",
                   "LISBON": "Mogadishu", "MOHENJO_DARO": "Mohenjo-Daro", "PALENQUE": "Mitla"}
        host = [key.removeprefix("CIVILIZATION_") for key, in self.db.execute("""
            SELECT CivilizationType FROM Civilizations
            WHERE StartingCivilizationLevelType='CIVILIZATION_LEVEL_CITY_STATE'""")]
        roster = json.loads((ROOT / 'data/city_states.json').read_text())["roster"]
        simulation = [row["name"] for row in roster if row.get("shipped") and row.get("implemented")]
        self.assertEqual(len(host), 48)
        self.assertCountEqual([renamed.get(key, key.replace("_", " ")).lower() for key in host],
                              [name.lower() for name in simulation])

    def check(self, name, kind, *, owner=None, subject=None, **args):
        # Walk the actual grant from trait to modifier. Old or disconnected
        # stock rows can still exist after an ability is replaced.
        rows = list(self.db.execute("""
            SELECT child.ModifierId, child.OwnerRequirementSetId, child.SubjectRequirementSetId
            FROM TraitModifiers t JOIN Modifiers m USING (ModifierId)
            JOIN ModifierArguments a USING (ModifierId)
            JOIN Modifiers child ON child.ModifierId=a.Value
            WHERE t.TraitType=? AND m.SubjectRequirementSetId='PLAYER_IS_SUZERAIN'
            AND m.ModifierType='MODIFIER_ALL_PLAYERS_ATTACH_MODIFIER'
            AND a.Name='ModifierId' AND child.ModifierType=?""",
            ("MINOR_CIV_" + name + "_TRAIT", "MODIFIER_PLAYER_" + kind)))
        actual = [(own, sub, dict(self.db.execute(
            "SELECT Name,Value FROM ModifierArguments WHERE ModifierId=?", (key,)))) for key, own, sub in rows]
        self.assertIn((owner, subject, args), actual, name)
        return len(rows)

    def test_visible_resources_and_banking(self):
        for key in ("IRON", "HORSES", "COAL", "NITER", "OIL", "ALUMINUM", "URANIUM"):
            self.assertEqual(self.check("HATTUSA", "ADJUST_FREE_RESOURCE_IMPORT_EXTRACTION",
                                        subject=f"BBG_PLAYER_CAN_SEE_RESOURCE_{key}_REQSET",
                                        ResourceType="RESOURCE_" + key, Amount="2"), 7)
        kind = "ADJUST_FREE_RESOURCE_IMPORT"
        self.check("ZANZIBAR", kind, Amount="1", ResourceType="RESOURCE_CINNAMON")
        self.check("ZANZIBAR", kind, owner="BBG_UTILS_PLAYER_HAS_TECH_BANKING",
                   Amount="1", ResourceType="RESOURCE_CLOVES")

    def test_eureka_instead_of_peace_and_city_districts(self):
        self.check("GENEVA", "ADJUST_TECHNOLOGY_BOOST", Amount="5")
        self.assertEqual(list(self.db.execute("""
            SELECT t.ModifierId FROM TraitModifiers t JOIN Modifiers m USING(ModifierId)
            WHERE t.TraitType='MINOR_CIV_GENEVA_TRAIT' AND m.SubjectRequirementSetId='PLAYER_IS_SUZERAIN'""")),
            [("BBG_GENEVA_UNIQUE_INFLUENCE_EUREKAS_MODIFIER",)])
        self.check("JERUSALEM", "CITIES_ADJUST_CITY_YIELD_CHANGE", subject="BBG_CITY_HAS_DISTRICT_HOLY_SITE",
                   Amount="1", YieldType="YIELD_GOLD")
        self.check("MEXICO_CITY", "CITIES_ADJUST_CITY_AMENITIES_FROM_CITY_STATES",
                   subject="REQSET_CITY_HAS_AQUEDUCT", Amount="1")

    def test_works_and_coastal_district_exclusions(self):
        for key, amount in (("ARTIFACT", "1"), ("RELIC", "1"), ("WRITING", "2")):
            self.check("BABYLON", "CITIES_ADJUST_GREATWORK_YIELD", subject="BBG_PLAYER_IS_NOT_ELEANOR",
                       GreatWorkObjectType="GREATWORKOBJECT_" + key, YieldChange=amount, YieldType="YIELD_SCIENCE")
        for req in ("BBG_SPECIAL_DISTRICT_ON_COAST", "SPECIAL_DISTRICT_ON_COAST_EXPLORATION_BBG"):
            self.check("NAN_MADOL", "DISTRICTS_ADJUST_YIELD_CHANGE", subject=req,
                       YieldType="YIELD_CULTURE", Amount="1")
        exclusions = set(self.db.execute("""
            SELECT r.RequirementType,r.Inverse,a.Value FROM RequirementSetRequirements s
            JOIN Requirements r USING(RequirementId) LEFT JOIN RequirementArguments a USING(RequirementId)
            WHERE s.RequirementSetId='BBG_SPECIAL_DISTRICT_ON_COAST'"""))
        self.assertEqual(exclusions, {("REQUIREMENT_PLOT_ADJACENT_TO_COAST", 0, None)} |
                         {("REQUIREMENT_PLOT_DISTRICT_TYPE_MATCHES", 1, "DISTRICT_" + kind) for kind in
                          ("AQUEDUCT", "CANAL", "CITY_CENTER", "DAM", "NEIGHBORHOOD", "SPACEPORT", "WONDER")})

    def test_trade_modifier_scopes(self):
        self.check("CHINGUETTI", "ADJUST_TRADE_ROUTE_YIELD", Amount="4", YieldType="YIELD_FAITH")
        abroad = "ADJUST_TRADE_ROUTE_YIELD_FOR_INTERNATIONAL"
        self.check("LISBON", abroad, Amount="2", YieldType="YIELD_GOLD")
        self.check("LISBON", "UNITS_GRANT_ABILITY", subject="UNIT_IS_TRADER",
                   AbilityType="ABILITY_ECONOMIC_GOLDEN_AGE_PLUNDER_IMMUNITY")
        self.check("SINGAPORE", abroad, Amount="2", YieldType="YIELD_PRODUCTION")
        self.check("ANTIOCH", "CITIES_ADJUST_TRADE_ROUTE_YIELD_PER_DESTINATION_LUXURY_FOR_INTERNATIONAL",
                   Amount="2", YieldType="YIELD_GOLD")
        self.check("KUMASI", "ADJUST_TRADE_ROUTES_CITY_STATE_YIELD", Amount="2", YieldType="YIELD_CULTURE")
        for kind in ("GOLD", "CULTURE"):
            self.check("KUMASI", "CITIES_ADJUST_CITY_STATE_TRADE_ROUTE_DISTRICT_YIELD",
                       Amount="1", YieldType="YIELD_" + kind)
        for kind, amount in (("GOLD", "2"), ("FAITH", "1")):
            self.check("SAMARKAND", "ADJUST_TRADE_ROUTE_YIELD_PER_IMPROVEMENT_AT_LOCATION_BABYLON",
                       ImprovementType="IMPROVEMENT_TRADING_DOME", Amount=amount, YieldType="YIELD_" + kind)

    def test_johannesburg_grants_once_per_class_and_again_for_each_technology(self):
        rows = self.db.execute("""
            SELECT parent.ModifierId, child.ModifierId, child.OwnerRequirementSetId,
                   child.SubjectRequirementSetId
            FROM TraitModifiers t JOIN Modifiers parent USING (ModifierId)
            JOIN ModifierArguments a USING (ModifierId) JOIN Modifiers child ON child.ModifierId=a.Value
            WHERE t.TraitType='MINOR_CIV_JOHANNESBURG_TRAIT'
                  AND parent.ModifierType='MODIFIER_ALL_PLAYERS_ATTACH_MODIFIER'
                  AND parent.OwnerRequirementSetId IS NULL
                  AND parent.SubjectRequirementSetId='PLAYER_IS_SUZERAIN'
                  AND a.Name='ModifierId'
                  AND child.ModifierType='MODIFIER_PLAYER_CITIES_ADJUST_CITY_YIELD_CHANGE'
        """).fetchall()
        combinations = []
        for parent, child, owner, subject in rows:
            args = dict(self.db.execute(
                "SELECT Name,Value FROM ModifierArguments WHERE ModifierId=?", (parent,)))
            self.assertEqual(args, {"ModifierId": child, "YieldType": "YIELD_PRODUCTION", "Amount": "1"})
            self.assertFalse(self.db.execute(
                "SELECT 1 FROM ModifierArguments WHERE ModifierId=?", (child,)).fetchone())
            tech = None
            if owner:
                techs = self.db.execute("""
                    SELECT Value FROM RequirementSetRequirements JOIN Requirements USING (RequirementId)
                    JOIN RequirementArguments USING (RequirementId)
                    WHERE RequirementSetId=? AND RequirementType='REQUIREMENT_PLAYER_HAS_TECHNOLOGY'
                          AND Inverse=0 AND Name='TechnologyType'""", (owner,)).fetchall()
                [(tech,)] = techs
            kinds = self.db.execute("""
                SELECT ResourceClassType, ResourceType FROM RequirementSetRequirements
                JOIN RequirementSets USING (RequirementSetId) JOIN Requirements USING (RequirementId)
                JOIN RequirementArguments USING (RequirementId) JOIN Resources ON ResourceType=Value
                WHERE RequirementSetId=? AND RequirementSetType='REQUIREMENTSET_TEST_ANY'
                      AND RequirementType='REQUIREMENT_CITY_HAS_RESOURCE_TYPE_IMPROVED'
                      AND Inverse=0 AND RequirementArguments.Name='ResourceType'""", (subject,)).fetchall()
            resource_class = kinds[0][0]
            expected = list(self.db.execute("""
                SELECT ResourceClassType, ResourceType FROM Resources WHERE ResourceClassType=?
                      AND ResourceType LIKE 'RESOURCE_%'""", (resource_class,)))
            self.assertCountEqual(kinds, expected)
            combinations.append((tech, resource_class))
        self.assertCountEqual(combinations, [
            (tech, "RESOURCECLASS_" + kind) for kind in ("BONUS", "LUXURY", "STRATEGIC")
            for tech in (None, "TECH_BALLISTICS", "TECH_INDUSTRIALIZATION")
        ])


if __name__ == "__main__":
    unittest.main()

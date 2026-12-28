"""Read the Government Plaza grants and their conditions in a resolved private game."""

import os
from pathlib import Path
import sqlite3
import unittest


@unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private game with league mods")
class Plaza(unittest.TestCase):
    def setUp(self):
        uri = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve().as_uri()
        self.db = sqlite3.connect(uri + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(self.db.close)

    def arguments(self, modifier):
        return dict(self.db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (modifier,)))

    def test_all_nine_buildings_pay_nkisi_and_each_tier_shares_one_diplomat(self):
        tiers = [("CONQUEST", "TALL", "WIDE"), ("FAITH", "CITYSTATES", "SPIES"), ("CULTURE", "SCIENCE", "MILITARY")]
        for tier, choices in enumerate(tiers, 1):
            key = f"BBG_AUSTRIA_GRANT_DIPLOMAT_{tier}"
            modifier = self.db.execute("""
                SELECT ModifierType, OwnerRequirementSetId, RunOnce, Permanent
                FROM Modifiers WHERE ModifierId=?""", (key,)).fetchone()
            self.assertEqual(modifier, ("MODIFIER_SINGLE_CITY_GRANT_GREAT_PERSON_CLASS_IN_CITY",
                                        "BBG_PLAYER_IS_LEADER_MER_MARIA_THERESA_REQSET", 1, 1))
            self.assertEqual(self.arguments(key), {"Amount": "1", "GreatPersonClassType": "GREAT_PERSON_CLASS_AUSTRIAN_DIPLOMAT"})
            self.assertEqual(list(self.db.execute("""
                SELECT Value FROM RequirementSetRequirements JOIN RequirementArguments USING (RequirementId)
                WHERE Name='LeaderType' AND RequirementSetId=?""", (modifier[1],))),
                [("LEADER_MER_MARIA_THERESA",)])
            self.assertEqual(set(self.db.execute("SELECT BuildingType FROM BuildingModifiers WHERE ModifierId=?", (key,))),
                             {("BUILDING_GOV_" + name,) for name in choices})
            for name in choices:
                relic = "BBG_KONGO_RELIC_GOVBUILDING_" + name
                self.assertEqual(self.arguments(relic), {"Amount": "1"})
                self.assertEqual(list(self.db.execute("""
                    SELECT TraitType, ModifierType, RunOnce, Permanent, Value
                    FROM TraitModifiers JOIN Modifiers USING (ModifierId)
                    JOIN RequirementSetRequirements ON RequirementSetId=OwnerRequirementSetId
                    JOIN RequirementArguments USING (RequirementId)
                    WHERE ModifierId=? AND Name='BuildingType'""", (relic,))),
                    [("TRAIT_CIVILIZATION_NKISI", "MODIFIER_PLAYER_GRANT_RELIC", 1, 1, "BUILDING_GOV_" + name)])

    def test_diplomats_and_raffles_use_the_same_loyalty_attachment(self):
        great = "GREAT_PERSON_INDIVIDUAL_"
        action = "GREATPERSON_CITY_STATE_ABSORB_EXPANSIONS"
        person_class = "GREAT_PERSON_CLASS_AUSTRIAN_DIPLOMAT"
        self.assertEqual(self.db.execute("SELECT UnitType FROM GreatPersonClasses WHERE GreatPersonClassType=?",
                                         (person_class,)).fetchone(), ("UNIT_GREAT_DIPLOMAT",))
        expected = {great + "AUSTRIA_" + str(i) for i in range(1, 13)}
        self.assertEqual(set(self.db.execute("""
            SELECT GreatPersonIndividualType, ActionCharges, ActionRequiresSuzerainTerritory, ModifierId
            FROM GreatPersonIndividuals JOIN GreatPersonIndividualActionModifiers USING (GreatPersonIndividualType)
            WHERE GreatPersonClassType=?""", (person_class,))), {(p, 1, 1, action) for p in expected})
        self.assertEqual(list(self.db.execute("""
            SELECT ModifierId FROM GreatPersonIndividualActionModifiers WHERE GreatPersonIndividualType=?""",
            (great + "STAMFORD_RAFFLES",))), [(action,)])
        self.assertEqual(self.arguments(self.arguments(action)["ModifierId"]), {"Amount": "10"})
        self.assertEqual(set(self.db.execute("""
            SELECT GreatPersonIndividualType FROM GreatPersonIndividualBirthModifiers
            WHERE ModifierId='BBG_DIPLOMAT_PASSIVE'""")), {(p,) for p in expected})

    def test_diplomats_palace_favor_is_capped_and_excludes_city_state_neighbors(self):
        self.assertEqual(self.arguments("BBG_DIPLOMAT_PASSIVE"), {"Amount": "1"})
        row = self.db.execute("""
            SELECT OwnerStackLimit, SubjectStackLimit, Permanent, SubjectRequirementSetId FROM Modifiers
            WHERE ModifierId='BBG_DIPLOMAT_PASSIVE'""").fetchone()
        self.assertEqual(row[:3], (1, 1, 0))
        self.assertEqual(set(self.db.execute("""
            SELECT RequirementType, Inverse, Name, Value FROM RequirementSetRequirements
            JOIN Requirements USING (RequirementId) LEFT JOIN RequirementArguments USING (RequirementId)
            WHERE RequirementSetId=?""", (row[3],))), {
                ("REQUIREMENT_UNIT_IN_OWNER_TERRITORY", 1, None, None),
                ("REQUIREMENT_PLOT_ADJACENT_BUILDING_TYPE_MATCHES", 0, "BuildingType", "BUILDING_PALACE"),
                ("REQUIREMENT_PLOT_PROPERTY_MATCHES", 1, "PropertyMinimum", "1"),
                ("REQUIREMENT_PLOT_PROPERTY_MATCHES", 1, "PropertyName", "CS_ADJACENT_BBG"),
            })


if __name__ == "__main__":
    unittest.main()

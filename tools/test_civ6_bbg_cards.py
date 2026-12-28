"""Policy rows checked separately from the shared numeric comparison."""

from contextlib import closing
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as values  # noqa: E402
import civ6_cpl_units as units  # noqa: E402


def league():
    public = "PUBLICTRANSPORT_FARMREPLACEGOLD"
    move = "BBG_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT"
    label = "BBG_MERCHANT_REPUBLIC_ADD_EMBARKED_ABILITY_TEXT_ONLY"
    return {
        "RequirementSets": {}, "Requirements": {}, "RequirementSetRequirements": {},
        "RequirementArguments": {}, "Units": {}, "UnitAbilityModifiers": {},
        "PolicyModifiers": {("POLICY_GOV_MERCHANT_REPUBLIC", move): {}},
        "GovernmentModifiers": {("GOVERNMENT_MERCHANT_REPUBLIC", move): {}},
        "Modifiers": {
            (public,): {"ModifierType": "MODIFIER_PLAYER_DISTRICT_CREATE_YIELD"},
            (move,): {"ModifierType": "MODIFIER_PLAYER_ADJUST_EMBARKED_MOVEMENT"},
            (label,): {"ModifierType": "MODIFIER_PLAYER_UNITS_GRANT_ABILITY"},
        },
        "ModifierArguments": {
            (public, "Amount"): {"Value": "50"},
            (public, "ImprovementType"): {"Value": "IMPROVEMENT_FARM"},
            (public, "DistrictType"): {"Value": "DISTRICT_NEIGHBORHOOD"},
            (public, "MustReplaceImprovement"): {"Value": "true"},
            (public, "YieldBasedOnAppeal"): {"Value": "1"},
            (public, "YieldType"): {"Value": "YIELD_GOLD"},
            (move, "Amount"): {"Value": "1"},
            (label, "AbilityType"): {"Value": "BBG_ABILITY_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT"},
        },
    }


class VerifiedCards(unittest.TestCase):
    def test_only_a_farm_replacement_paying_by_appeal_passes(self):
        tables = league()
        self.assertEqual(len(values.league_card_parts(tables)), 4)
        for key, changed in (("MustReplaceImprovement", "0"), ("ImprovementType", "IMPROVEMENT_MINE"),
                             ("Amount", "100"), ("YieldBasedOnAppeal", "0")):
            tables = league()
            tables["ModifierArguments"]["PUBLICTRANSPORT_FARMREPLACEGOLD", key]["Value"] = changed
            self.assertNotIn(("POLICY_PUBLIC_TRANSPORT", "PUBLICTRANSPORT_FARMREPLACEGOLD"),
                             values.league_card_parts(tables))

    def test_merchant_republic_label_must_be_inert_and_the_movement_must_be_separate(self):
        label = "BBG_MERCHANT_REPUBLIC_ADD_EMBARKED_ABILITY_TEXT_ONLY"
        tables = league()
        tables["GovernmentModifiers"].clear()
        self.assertNotIn(("GOVERNMENT_MERCHANT_REPUBLIC", label), values.league_card_parts(tables))
        self.assertIn(("POLICY_GOV_MERCHANT_REPUBLIC", label), values.league_card_parts(tables))
        tables["UnitAbilityModifiers"]["BBG_ABILITY_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT", "bonus"] = {}
        self.assertNotIn(("POLICY_GOV_MERCHANT_REPUBLIC", label), values.league_card_parts(tables))

    def test_jahazi_requires_expanded_and_all_four_naval_cards(self):
        tables = league()
        tables["Units"]["UNIT_SUK_JAHAZI",] = {}
        self.assertNotIn(("POLICY_NAVAL_GUILDS", "POLICY_SUK_JAHAZI_PRODUCTION"),
                         values.league_card_parts(tables))
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE PolicyModifiers (PolicyType, ModifierId);
                CREATE TABLE Modifiers (ModifierId, ModifierType, RunOnce, Permanent,
                    OwnerRequirementSetId, SubjectRequirementSetId);
                CREATE TABLE ModifierArguments (ModifierId, Name, Value);
                INSERT INTO Modifiers VALUES ('POLICY_SUK_JAHAZI_PRODUCTION',
                    'MODIFIER_PLAYER_UNITS_ADJUST_UNIT_PRODUCTION', 0, 0, NULL, NULL);
                INSERT INTO ModifierArguments VALUES ('POLICY_SUK_JAHAZI_PRODUCTION', 'Amount', '100');
                INSERT INTO ModifierArguments VALUES ('POLICY_SUK_JAHAZI_PRODUCTION', 'UnitType', 'UNIT_SUK_JAHAZI');
            """)
            for name in ("POLICY_MARITIME_INDUSTRIES", "BBG_POLICY_NAVAL_GUILDS",
                         "POLICY_PRESS_GANGS", "POLICY_INTERNATIONAL_WATERS"):
                self.assertFalse(units.jahazi_production(db))
                db.execute("INSERT INTO PolicyModifiers VALUES (?, 'POLICY_SUK_JAHAZI_PRODUCTION')", (name,))
            self.assertTrue(units.jahazi_production(db))
            db.execute("UPDATE ModifierArguments SET Value='50' WHERE Name='Amount'")
            self.assertFalse(units.jahazi_production(db))


if __name__ == "__main__":
    unittest.main()

"""Check the league's active Caesar grants against a resolved gameplay database."""

import json
import os
from pathlib import Path
import sqlite3
import unittest

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(DATABASE, "requires a private BBG gameplay database")
class LeagueCaesar(unittest.TestCase):
    def setUp(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        self.db = sqlite3.connect(uri, uri=True)
        self.addCleanup(self.db.close)

    def conditions(self, key, mode="ALL"):
        rows = self.db.execute("""
            SELECT s.RequirementSetType, r.RequirementType, r.Inverse, a.Name, a.Value
            FROM RequirementSets s JOIN RequirementSetRequirements sr USING (RequirementSetId)
            JOIN Requirements r USING (RequirementId)
            LEFT JOIN RequirementArguments a USING (RequirementId)
            WHERE s.RequirementSetId=?
            """, (key,))
        result = {}
        for test, kind, inverse, name, value in rows:
            self.assertEqual(test, "REQUIREMENTSET_TEST_" + mode)
            result.setdefault((kind, inverse), {})[name] = value
        return result

    def test_founding_and_foreign_city_rules_and_stock_replacements(self):
        traits = dict(self.db.execute("""
            SELECT m.ModifierType, m.ModifierId FROM TraitModifiers t JOIN Modifiers m USING (ModifierId)
            WHERE t.TraitType='TRAIT_LEADER_CAESAR' AND m.ModifierType!='MODIFIER_PLAYER_UNITS_GRANT_ABILITY'
            """))
        self.assertEqual(traits, {
            "MODIFIER_PLAYER_CITIES_GRANT_UNIT_BY_CLASS": "BBG_TRAIT_GRANT_FREE_MELEE_UNIT_ON_NEW_CITY",
            "MODIFIER_PLAYER_CULTURE_ADJUST_GOVERNMENT_SLOTS_MODIFIER": "BBG_CAESAR_FREE_WILDCARD_SLOT",
            "MODIFIER_PLAYER_UNITS_ADJUST_UNIT_NO_BARB_XP_LIMIT": "TRAIT_CAESAR_NO_XP_LIMIT",
        })
        self.assertEqual(set(self.db.execute("""
            SELECT m.Permanent, a.Name, CASE WHEN a.Value='true' THEN '1' ELSE a.Value END,
                   m.SubjectRequirementSetId
            FROM TraitModifiers t JOIN Modifiers m USING (ModifierId)
            JOIN ModifierArguments a USING (ModifierId) WHERE t.TraitType='TRAIT_LEADER_CAESAR'
              AND m.ModifierType!='MODIFIER_PLAYER_UNITS_GRANT_ABILITY'
            """)), {
                (1, "UnitPromotionClassType", "PROMOTION_CLASS_MELEE", "BBG_CITY_FOUNDER_NOT_CAPITAL_REQUIREMENTS"),
                (0, "GovernmentSlotType", "SLOT_WILDCARD", "BBG_CAESAR_WILDCARD_REQSET"),
                (0, "NoLimit", "1", None),
            })
        self.assertEqual(self.conditions("BBG_CITY_FOUNDER_NOT_CAPITAL_REQUIREMENTS"), {
            ("REQUIREMENT_PLAYER_HAS_CIVIC", 0): {"CivicType": "CIVIC_CODE_OF_LAWS"},
            ("REQUIREMENT_CITY_TRANSFER_TYPE_MATCHES", 0): {"TransferType": "BY_SETTLER"},
        })
        self.assertEqual(self.conditions("BBG_CAESAR_WILDCARD_REQSET"), {
            ("REQUIREMENT_COLLECTION_COUNT_ATLEAST", 0): {
                "Count": "1", "CollectionType": "COLLECTION_PLAYER_CITIES",
                "RequirementSetId": "BBG_CAESAR_CAPTURED_CITY_NOT_CS_REQSET",
            },
        })
        other = "BBG_CAESAR_CAPTURED_NOT_CS_OR_RECONQUEST_REQSET"
        self.assertEqual(self.conditions("BBG_CAESAR_CAPTURED_CITY_NOT_CS_REQSET"), {
            ("REQUIREMENT_CITY_IS_ORIGINAL_OWNER", 1): {None: None},
            ("REQUIREMENT_REQUIREMENTSET_IS_MET", 0): {"RequirementSetId": other},
        })
        self.assertEqual(self.conditions(other, "ANY"), {
            ("REQUIREMENT_PLOT_PROPERTY_MATCHES", 1): {"PropertyMinimum": "1", "PropertyName": "CS_CAPITAL_BBG"},
            ("REQUIREMENT_PLOT_PROPERTY_MATCHES", 0): {
                "PropertyMinimum": "1", "PropertyName": "CAESAR_MAJOR_RECONQUEST_BBG"},
        })

    def test_experience_switches_at_the_owners_medieval_era(self):
        rows = self.db.execute("""
            SELECT m.SubjectRequirementSetId, x.SubjectRequirementSetId, tags.Tag, v.Value
            FROM TraitModifiers t JOIN Modifiers m USING (ModifierId)
            JOIN ModifierArguments a USING (ModifierId) JOIN TypeTags tags ON tags.Type=a.Value
            JOIN UnitAbilityModifiers b ON b.UnitAbilityType=a.Value JOIN Modifiers x ON x.ModifierId=b.ModifierId
            JOIN ModifierArguments v ON v.ModifierId=x.ModifierId
            WHERE t.TraitType='TRAIT_LEADER_CAESAR' AND m.ModifierType='MODIFIER_PLAYER_UNITS_GRANT_ABILITY'
              AND a.Name='AbilityType' AND x.ModifierType='MODIFIER_PLAYER_UNIT_ADJUST_UNIT_EXPERIENCE_MODIFIER'
              AND v.Name='Amount'
            """)
        early = "BBG_PLAYER_IS_NOT_IN_ERA_MEDIEVAL_REQSET"
        late = "BBG_PLAYER_IS_IN_ERA_MEDIEVAL_REQUIREMENTS"
        tags = ("CLASS_MELEE", "CLASS_HEAVY_CAVALRY", "CLASS_SIEGE")
        self.assertCountEqual(rows, [(early, early, tag, "50") for tag in tags]
                              + [(late, late, "CLASS_ALL_COMBAT_UNITS", "100")])
        for gate, inverse in ((early, 1), (late, 0)):
            self.assertEqual(self.conditions(gate), {
                ("REQUIREMENT_PLAYER_ERA_AT_LEAST", inverse): {"EraType": "ERA_MEDIEVAL"}})
        tagged = {row[0] for row in self.db.execute("""
            SELECT DISTINCT u.UnitType FROM Units u JOIN TypeTags t ON u.UnitType=t.Type
            WHERE t.Tag IN (?, ?, ?)
            """, tags)}
        by_class = {row[0] for row in self.db.execute("""
            SELECT UnitType FROM Units WHERE PromotionClass IN (?, ?, ?)
            """, tuple("PROMOTION_" + tag for tag in tags))}
        self.assertEqual(by_class - tagged, {"UNIT_SUMERIAN_WAR_CART"})
        extra = {"UNIT_LAHORE_NIHANG"}
        if self.db.execute("SELECT 1 FROM Units WHERE UnitType='UNIT_CVS_TAINO_UU'").fetchone():
            extra.add("UNIT_CVS_TAINO_UU")
        self.assertEqual(tagged - by_class, extra)

    def test_exact_promotions_that_add_strength(self):
        promotions = json.loads((ROOT / "data/promotions.json").read_text(encoding="utf-8"))
        classes = {"melee", "heavy_cavalry", "siege", "ranged"}
        boosted = {key for key, p in promotions.items() if p["class"] in classes}
        rows = self.db.execute("""
            SELECT u.UnitPromotionType, m.OwnerRequirementSetId, m.SubjectRequirementSetId, a.Name, a.Value
            FROM UnitPromotionModifiers u JOIN Modifiers m USING (ModifierId)
            JOIN ModifierArguments a USING (ModifierId)
            WHERE u.ModifierId GLOB 'BBG_CAESAR_PROMOTION_*'
              AND m.ModifierType='MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH'
            """)
        gate = "BBG_PLAYER_IS_LEADER_JULIUS_CAESAR_REQSET"
        self.assertCountEqual(rows, [("PROMOTION_" + key.upper(), gate, None, "Amount", "1") for key in boosted])
        self.assertEqual(self.conditions(gate, "ANY"), {
            ("REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES", 0): {"LeaderType": "LEADER_JULIUS_CAESAR"}})


if __name__ == "__main__":
    unittest.main()

"""Verify league support movement against active, resolved gameplay rows."""

from contextlib import closing
import os
from pathlib import Path
import sqlite3
import unittest

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


@unittest.skipUnless(DATABASE, "requires a private BBG gameplay database")
class LeagueSupportMovement(unittest.TestCase):
    def test_all_grants_have_the_expected_unit_class_radius_and_era(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            effects = list(db.execute("""
                SELECT u.UnitType, m.ModifierId, m.ModifierType, m.SubjectStackLimit,
                       m.OwnerRequirementSetId, m.SubjectRequirementSetId, arg.Name, arg.Value
                FROM Units u JOIN TypeTags t ON t.Type=u.UnitType JOIN TypeTags b USING (Tag)
                JOIN UnitAbilities a ON a.UnitAbilityType=b.Type
                JOIN UnitAbilityModifiers um USING (UnitAbilityType)
                JOIN Modifiers m USING (ModifierId) JOIN ModifierArguments arg USING (ModifierId)
                WHERE a.Inactive=0 AND a.UnitAbilityType GLOB 'BBG_*_MOVEMENT_AOE_MELEE_*'
                """))

            def conditions(key, mode="ALL"):
                rows = db.execute("""
                    SELECT s.RequirementSetType, r.RequirementType, r.Inverse, a.Name, a.Value
                    FROM RequirementSets s JOIN RequirementSetRequirements sr USING (RequirementSetId)
                    JOIN Requirements r USING (RequirementId)
                    LEFT JOIN RequirementArguments a USING (RequirementId)
                    WHERE s.RequirementSetId=?
                    """, (key,))
                result = {}
                for test, kind, inverse, name, value in rows:
                    self.assertEqual((test, inverse), ("REQUIREMENTSET_TEST_" + mode, 0))
                    self.assertIsNotNone(value)
                    result.setdefault((kind, name), []).append(value)
                return result

            classes = {"MELEE", "RANGED", "ANTI_CAVALRY", "NIHANG", "MONK"}
            grants = set()
            self.assertEqual(len(effects), 15)
            self.assertEqual(len({row[1] for row in effects}), 15)
            for source, _, effect, limit, owner, reqs, name, amount in effects:
                self.assertEqual((effect, limit, owner, name, amount),
                                 ("MODIFIER_PLAYER_UNITS_ADJUST_MOVEMENT", 1, None, "Amount", "1"))
                rule = conditions(reqs)
                self.assertEqual(rule.pop(("REQUIREMENT_PLOT_ADJACENT_TO_OWNER", "MinDistance")), ["0"])
                recipient, = rule.pop(("REQUIREMENT_UNIT_PROMOTION_CLASS_MATCHES", "UnitPromotionClass"))
                category = recipient.removeprefix("PROMOTION_CLASS_")
                grants.add((source, category))
                if source != "UNIT_MEDIC":
                    gate, = rule.pop(("REQUIREMENT_REQUIREMENTSET_IS_MET", "RequirementSetId"))
                    eras = ["ERA_ANCIENT", "ERA_CLASSICAL"]
                    if source == "UNIT_SIEGE_TOWER" and category not in {"NIHANG", "MONK"}:
                        eras += ["ERA_MEDIEVAL", "ERA_RENAISSANCE"]
                    era_set = conditions(gate, "ANY")
                    self.assertCountEqual(era_set.pop(("REQUIREMENT_UNIT_ERA_TYPE_MATCHES", "EraType")), eras)
                    self.assertEqual(era_set, {})
                self.assertEqual(rule, {})
            sources = {"UNIT_MEDIC", "UNIT_BATTERING_RAM", "UNIT_SIEGE_TOWER"}
            self.assertEqual(grants, {(unit, category) for unit in sources for category in classes})


if __name__ == "__main__":
    unittest.main()

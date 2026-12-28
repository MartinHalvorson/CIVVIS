"""Check conditional combat and purchase rules against private Premier evidence."""

import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_conditions as conditions  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class LeagueConditions(unittest.TestCase):
    def test_values_and_targets_are_carried_together(self):
        for key in conditions.SUBJECTS:
            self.assertNotIn(key, bbg.STILL_DIFFERENT)
        abilities = json.loads((bbg.OUT / "abilities.json").read_text())
        self.assertEqual(abilities["spear_of_fionn_adjust_combat_strength"], 3)
        self.assertEqual(abilities["great_turkish_bombard_strength"], 3)
        self.assertEqual(abilities["minor_civ_ngazargamu_armory_purchase_bonus"], 10)
        zulu = json.loads((bbg.OUT / "civs.json").read_text())["Zulu"]
        self.assertEqual(zulu["effects"]["formation_combat_strength"], 2)
        cry = json.loads((bbg.OUT / "promotions.json").read_text())["battlecry"]
        self.assertEqual(cry["effects"]["attack_vs_melee_ranged"], 5)
        for kind in ("Melee", "Ranged", "Anti-Cavalry", "Recon", "Nihang", "Warrior Monk"):
            self.assertIn(kind, cry["note"])

    def test_unknown_differences_are_never_silenced(self):
        rows = {key: [row + ": to what" for row in ids] for key, ids in conditions.SUBJECTS.items()}
        rows["extra"] = ["OTHER: owner"]
        with patch.object(conditions, "verify") as check:
            bad = dict(rows)
            bad["abilities/great_turkish_bombard_strength"] = ["GREAT_TURKISH_BOMBARD_STRENGTH: owner"]
            with self.assertRaisesRegex(ValueError, "great_turkish"):
                conditions.take_verified({}, bad)
            self.assertEqual(set(bad), set(rows))
            conditions.take_verified({}, rows)
            self.assertEqual(rows, {"extra": ["OTHER: owner"]})
            self.assertEqual(check.call_count, 2)


@unittest.skipUnless(DATABASE, "requires the resolved Premier host database")
class ConditionalModifiers(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tables = bbg.fidelity.load_cache_database(Path(DATABASE)).tables

    def test_actual_conditions_and_owners(self):
        conditions.verify(self.tables)

    def test_equal_amounts_with_different_targets_fail(self):
        tables = self.tables
        for table, key, field, wrong in (
            ("RequirementArguments", ("BBG_OPPONENT_IS_MONK", "UnitPromotionClass"),
             "Value", "PROMOTION_CLASS_SIEGE"),
            ("Modifiers", ("TRAIT_LAND_ARMIES_COMBAT_STRENGTH",), "SubjectRequirementSetId", None),
            ("Modifiers", ("GREAT_TURKISH_BOMBARD_STRENGTH",),
             "SubjectRequirementSetId", "BUILDING_IS_ARMORY"),
            ("Modifiers", ("MINOR_CIV_NGAZARGAMU_UNIQUE_INFLUENCE_ARMORY_PURCHASE_BONUS",),
             "SubjectRequirementSetId", None),
            ("Modifiers", ("SPEAR_OF_FIONN_ADJUST_COMBAT_STRENGTH",), "SubjectRequirementSetId", None),
            ("RequirementArguments", ("REQUIRES_CITY_HAS_ORDU_BBG", "BuildingType"),
             "Value", "BUILDING_ARMORY"),
        ):
            with self.subTest(key=key), patch.dict(tables[table][key], {field: wrong}):
                with self.assertRaises(ValueError):
                    conditions.verify(tables)

    def test_extra_eligible_units_fail(self):
        tags = self.tables["TypeTags"]
        with patch.dict(tags, {("ABILITY_GREAT_TURKISH_BOMBARD", "CLASS_RANGED"): {}}):
            with self.assertRaisesRegex(ValueError, "Siege"):
                conditions.verify(self.tables)


if __name__ == "__main__":
    unittest.main()

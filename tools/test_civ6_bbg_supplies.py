"""Check the league buildings that deliver supplies independently of sources."""

import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402
import civ6_bbg_supplies as supplies  # noqa: E402


class StrategicSupply(unittest.TestCase):
    def test_each_grant_has_its_active_source(self):
        stock = overlay.fidelity.load_ours("buildings")
        patch = json.loads((overlay.OUT / "buildings.json").read_text())
        for host, resources in supplies.SUPPLIES.items():
            name = overlay.fidelity.slug("BUILDING_" + host, "BUILDING_")
            for resource, amount in resources.items():
                effect = resource.lower() + "_per_turn"
                if (name, resource) == ("airport", "ALUMINUM"):
                    effect = "free_" + effect
                self.assertNotIn(effect, stock[name].get("effects", {}))
                self.assertEqual(patch[name]["effects"][effect], amount)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a resolved Premier game")
    def test_accepted_rows_reject_changes_to_sources_amounts_and_visibility(self):
        path = Path(os.environ["CIVVIS_CPL_DATABASE"])
        tables = overlay.fidelity.load_cache_database(path).tables
        catalogue = overlay.fidelity.load_ours("buildings")
        self.assertEqual(supplies.apply(tables, catalogue), 19)
        for table, key, field, value in (
            ("Modifiers", ("BBG_AIRPORT_EXTRA_URANIUM",), "SubjectRequirementSetId", None),
            ("Modifiers", ("NITER_FROM_ARMORY_BBG",), "OwnerRequirementSetId", "BBG_PLAYER_CAN_SEE_RESOURCE_IRON_REQSET"),
            ("ModifierArguments", ("BBG_IRON_FOR_BARRACKS", "Amount"), "Value", "3"),
        ):
            with self.subTest(key=key):
                row = tables[table][key]
                previous, row[field] = row.get(field), value
                with self.assertRaisesRegex(ValueError, "strategic supply"):
                    supplies.apply(tables, catalogue)
                row[field] = previous
        self.assertEqual(supplies.everybody(tables), 5)
        coal = tables["ModifierArguments"]["COAL_BASE_AMOUNT_MODIFIER", "Amount"]
        coal["Value"] = "2"
        with self.assertRaisesRegex(ValueError, "every player: .'COAL_BASE_AMOUNT_MODIFIER'"):
            supplies.everybody(tables)
        del tables["BuildingModifiers"]["BUILDING_ORDU", "BBG_HORSES_FOR_STABLES"]
        with self.assertRaisesRegex(ValueError, "ORDU"):
            supplies.apply(tables, catalogue)


if __name__ == "__main__":
    unittest.main()

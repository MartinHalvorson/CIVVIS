"""The league's Audience Chamber, Foreign Ministry and Intelligence Agency."""

import copy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402
import civ6_bbg_plaza as plaza  # noqa: E402


def league_tables() -> dict:
    """The rows of ``plaza.ROWS`` as the league's database has them."""
    tables = {name: {} for name in (
        "BuildingModifiers", "Modifiers", "ModifierArguments",
        "RequirementSets", "RequirementSetRequirements", "Requirements", "RequirementArguments")}
    governed, asks = "CITY_HAS_GOVERNOR_REQUIREMENTS", "REQUIRES_CITY_HAS_GOVERNOR"
    tables["RequirementSets"][governed,] = {"RequirementSetType": "REQUIREMENTSET_TEST_ALL"}
    tables["RequirementSetRequirements"][governed, asks] = {
        "RequirementSetId": governed, "RequirementId": asks}
    tables["Requirements"][asks,] = {"RequirementType": "REQUIREMENT_CITY_HAS_GOVERNOR"}
    for building, modifier, kind, cities, arguments, *_ in plaza.ROWS:
        tables["BuildingModifiers"]["BUILDING_" + building, modifier] = {}
        row = {"ModifierType": "MODIFIER_PLAYER_" + kind}
        if cities:
            row["SubjectRequirementSetId"] = governed
        tables["Modifiers"][modifier,] = row
        for name, value in arguments:
            tables["ModifierArguments"][modifier, name] = {"Value": value}
    return tables


class Plaza(unittest.TestCase):
    def test_the_overlay_has_the_leagues_figures(self):
        league = json.loads((overlay.OUT / "buildings.json").read_text())
        for *_, ours, effect, figure in plaza.ROWS:
            self.assertEqual(league[ours]["effects"][effect], figure, (ours, effect))

    def test_a_row_that_says_something_else_stops_the_run(self):
        tables = league_tables()
        buildings = {}
        self.assertEqual(plaza.apply(tables, buildings), len(plaza.ROWS))
        self.assertEqual(buildings["audience_chamber"]["effects"]["governor_city_food"], 3)
        for building, modifier, *_ in plaza.ROWS:
            with self.subTest(modifier=modifier):
                other = copy.deepcopy(tables)
                other["ModifierArguments"][modifier, "Amount"]["Value"] = "9"
                with self.assertRaises(ValueError):
                    plaza.apply(other, {})
                other = copy.deepcopy(tables)
                del other["BuildingModifiers"]["BUILDING_" + building, modifier]
                with self.assertRaises(ValueError):
                    plaza.apply(other, {})


if __name__ == "__main__":
    unittest.main()

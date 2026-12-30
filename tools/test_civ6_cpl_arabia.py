"""The Premier host pays Arabia once for Astrology and the Vizier for three milestones."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as abilities  # noqa: E402
from civ6_bbg_conditions import requirement  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


@unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
class LeagueArabia(unittest.TestCase):
    def test_attached_prophet_and_worship_grants(self):
        tables = fidelity.load_cache_database(Path(DATABASE)).tables
        held = abilities.attachments(tables)

        def check(name, trait, kind, owner=None, subject=None, **args):
            self.assertEqual(held.get(name), {("TraitModifiers", "TRAIT_" + trait)}, name)
            self.assertEqual(abilities.circumstances(tables, name, set()), {
                "type": "MODIFIER_PLAYER_" + kind, "once": ("0", "0"),
                "for whom": owner, "to what": subject, "arguments": sorted(args.items()),
            }, name)

        astrology = requirement("PLAYER_HAS_TECHNOLOGY", ("TechnologyType", "TECH_ASTROLOGY"))
        check("TRAIT_BONUS_GREAT_PROPHET_POINT_CPLMOD", "CIVILIZATION_LAST_PROPHET", "ADJUST_GREAT_PERSON_POINTS",
              subject=(None, (astrology,)), Amount="1", GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET")
        self.assertIn(("TRAIT_CIVILIZATION_LAST_PROPHET", "TRAIT_GUARANTEE_ONE_PROPHET"), tables["TraitModifiers"])
        reformed = requirement("PLAYER_HAS_CIVIC", ("CivicType", "CIVIC_REFORMED_CHURCH"))
        groups = []
        for kind, retired in (("FOUNDER", ["BELIEF_CHURCH_PROPERTY"]), ("ENHANCER", ["BELIEF_BURIAL_GROUNDS"]),
                              ("WORSHIP", [])):
            # Two unavailable older beliefs still appear in these lists.
            names = [row["BeliefType"] for row in tables["Beliefs"].values()
                     if row["BeliefClassType"] == "BELIEF_CLASS_" + kind]
            any_belief = tuple(requirement("PLAYER_FOUNDED_RELIGION_WITH_BELIEF", ("BeliefType", name))
                               for name in sorted(names + retired))
            groups.append(requirement("REQUIREMENTSET_IS_MET", nested=("REQUIREMENTSET_TEST_ANY", any_belief)))
        complete = ("REQUIREMENTSET_TEST_ALL", tuple(sorted(groups)))
        for prefix, owner, subject in (
            ("TRAIT_RELIGIOUS_BUILDING_MULTIPLIER_", None, None),
            ("BBG_ARABIA_MULTIPLIER_REFORMED_CHURCH_", (None, (reformed,)), None),
            ("BBG_ARABIA_MULTIPLIER_FINISHED_RELIGION_", None, complete),
        ):
            for yield_name in ("SCIENCE", "CULTURE", "FAITH"):
                check(prefix + yield_name, "LEADER_RIGHTEOUSNESS_OF_FAITH", "ADD_RELIGIOUS_BUILDING_MULTIPLIER",
                      owner, subject, Founder="1", Multiplier="5", YieldType="YIELD_" + yield_name)


if __name__ == "__main__":
    unittest.main()

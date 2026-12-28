"""Match league combat classes to their active unit tags in the resolved host."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_fidelity import slug  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
ALIASES = {
    "UNIT_GERMAN_PANZER": "panzer", "UNIT_ROMAN_ONAGER": "onager",
    "UNIT_ENGLISH_LONGBOWMAN": "longbowman",
    "UNIT_PHOENICIA_BIREME": "bireme", "UNIT_CVS_TAINO_UU": "macana",
    "UNIT_LIME_THULE_DOGSLED": "dogsled_hunter", "UNIT_MER_GRENZER": "grenzer",
    "UNIT_DLV_COG": "cog", "UNIT_SUK_TIBET_RTA_PA": "rta_pa",
}


def unit_name(host):
    return ALIASES.get(host, slug(host, "UNIT_"))


@unittest.skipUnless(DATABASE, "requires a private CPL gameplay database")
class LeagueClasses(unittest.TestCase):
    def test_tag_equivalence_on_every_military_unit_in_the_simulator(self):
        rows = {}
        for layer in ("data", "mods/better-balanced-game", "mods/cpl-practice"):
            path = ROOT / layer / "units.json"
            if path.exists():
                for kind, fields in json.loads(path.read_text(encoding="utf-8")).items():
                    rows.setdefault(kind, {}).update(fields)
        units = {kind: row for kind, row in rows.items() if row["class"] == "military"}
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            def tagged(ability):
                return {unit_name(unit) for unit, in db.execute("""
                    SELECT DISTINCT u.Type FROM TypeTags u JOIN TypeTags t USING (Tag)
                    JOIN UnitAbilities a ON a.UnitAbilityType=t.Type
                    JOIN UnitAbilityModifiers m USING (UnitAbilityType)
                    WHERE t.Type=? AND a.Inactive=0 AND u.Type GLOB 'UNIT_*'
                    """, ("BBG_ABILITY_" + ability,))}

            def classes(*names):
                return {k for k, row in units.items() if row.get("promotion_class") in names}

            self.assertEqual(tagged("ARTILLERY_DEFENSIBLE_DISTRICTS"), classes("siege"))
            self.assertEqual(list(db.execute("""
                SELECT m.ModifierType, m.OwnerRequirementSetId, r.RequirementType, r.Inverse,
                       amount.Name, amount.Value
                FROM UnitAbilityModifiers a JOIN Modifiers m USING (ModifierId)
                JOIN ModifierArguments amount USING (ModifierId)
                LEFT JOIN RequirementSetRequirements rs ON rs.RequirementSetId=m.SubjectRequirementSetId
                LEFT JOIN Requirements r ON r.RequirementId=rs.RequirementId
                WHERE a.UnitAbilityType='BBG_ABILITY_ARTILLERY_DEFENSIBLE_DISTRICTS'
                """)), [("MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", None,
                         "REQUIREMENT_OPPONENT_IS_DISTRICT", 0, "Amount", "5")])
            heavy = classes("heavy_cavalry") - {"war_cart"}
            self.assertEqual(tagged("HEAVY_CAVALRY_BONUS_VS_MELEE") & units.keys(), heavy)
            self.assertEqual(tagged("SUPPORT_NAVAL_MELEE") & units.keys(), classes("naval_melee"))
            normal = classes("ranged", "siege", "naval_ranged", "naval_raider", "naval_melee")
            no_support = normal | ({"ranger", "warakaq", "grenzer"} & units.keys())
            self.assertEqual(tagged("NO_SUPPORT_BONUS") & units.keys(), no_support)
            self.assertEqual(tagged("UNITS_MALUS_AGAINST_CITY_BEFORE_CLASSICAL"), {
                "archer", "bireme", "dogsled_hunter", "eagle_warrior", "gaesatae", "galley", "heavy_chariot",
                "hulche", "macana", "maryannu_chariot_archer", "okihtcitaw", "pitati_archer",
                "sabum_kibittum", "scout", "viking_longship", "war_cart", "warrior",
            })
            naval = {unit_name(unit) for unit, in db.execute("""
                SELECT t.Value FROM UnitAbilityModifiers a JOIN Modifiers m USING (ModifierId)
                JOIN ModifierArguments t USING (ModifierId) JOIN ModifierArguments amount USING (ModifierId)
                WHERE a.UnitAbilityType='BBG_ABILITY_SUPPORT_NAVAL_MELEE' AND t.Name='UnitType'
                  AND m.SubjectRequirementSetId='BBG_UNIT_IS_DEFENDER_IN_MELEE'
                  AND amount.Name='Amount' AND amount.Value='2'
                """)}
            self.assertEqual(naval & units.keys(), {k for k, row in units.items() if row.get("domain") == "sea"})
            self.assertEqual(dict(db.execute("""
                SELECT ModifierId, Value FROM UnitAbilityModifiers JOIN ModifierArguments USING (ModifierId)
                WHERE ModifierId IN ('BBG_HEAVY_CAVALRY_BONUS_VS_MELEE',
                    'BBG_NO_SUPPORT_BONUS_MODIFIER', 'BBG_UNITS_MINUS_AGAINST_CITY_BEFORE_CLASSICAL')
                """)), {"BBG_HEAVY_CAVALRY_BONUS_VS_MELEE": "3", "BBG_NO_SUPPORT_BONUS_MODIFIER": "-100",
                         "BBG_UNITS_MINUS_AGAINST_CITY_BEFORE_CLASSICAL": "-5"})


if __name__ == "__main__":
    unittest.main()

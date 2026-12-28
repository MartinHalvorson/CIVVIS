"""Keep private game identities and numeric ability conditions tied to the host."""

import json
import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_expanded as expanded  # noqa: E402
import civ6_cpl_bias as bias  # noqa: E402


class ExpandedRoster(unittest.TestCase):
    def test_new_civilizations_do_not_inherit_historical_identities(self):
        stock = json.loads((bias.ROOT / "data/civs.json").read_text())
        leaders = json.loads(expanded.OUTPUT.read_text())
        overlay = json.loads(bias.OUTPUT.read_text())
        self.assertEqual(len(leaders), 12)
        self.assertEqual({row["host"] for row in leaders}, {"LEADER_" + key for key in expanded.LEADERS})
        extra = {key: value for key, value in overlay.items() if key not in bias.civs()}
        self.assertEqual(set(extra), {name for name, _ in expanded.CIVS.values()})
        for row in leaders:
            self.assertEqual(row["civilization"], expanded.cpl_draft.CIVILIZATIONS[row["host"]])
            if row["civilization_ability"]:
                civ = stock.get(row["civ"], {}) | extra[row["civ"]]
                self.assertEqual(civ["leader"], row["name"])
                self.assertEqual(civ["ability"], row["civilization_ability"])
                self.assertFalse(civ.get("traits") or civ.get("agenda"))
            else:
                self.assertIn(row["civ"], bias.civs())

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private host game")
    def test_every_capital_and_trait_has_a_real_leader(self):
        db = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as connection:
            self.assertEqual(expanded.project(connection), json.loads(expanded.OUTPUT.read_text()))
            connection.executescript("""
                CREATE TEMP TABLE LeaderTraits AS SELECT * FROM main.LeaderTraits;
                DELETE FROM temp.LeaderTraits WHERE LeaderType='LEADER_JFD_OLYMPIAS';
            """)
            with self.assertRaisesRegex(ValueError, "LEADER_JFD_OLYMPIAS"):
                expanded.project(connection)

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private host game")
    def test_anacaona_policy_sources_and_eligibility(self):
        db = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as connection:
            self.assertTrue(expanded.anacaona_policies_match(connection))
            for table, mutation in (
                ("PolicyModifiers", "DELETE FROM PolicyModifiers WHERE ModifierId='BBG_POLICY_INSPIRATION_FOOD_DISTRICT_CAMPUS'"),
                ("ModifierArguments", """UPDATE ModifierArguments SET Value='2'
                    WHERE ModifierId='BBG_POLICY_STRATEGOS_FOOD_BUILDING_BARRACKS' AND Name='Amount'"""),
                ("Modifiers", """UPDATE Modifiers SET SubjectRequirementSetId=NULL
                    WHERE ModifierId='LIME_LILI_POLICY_CHARISMATIC_LEADER_AMENITIES'"""),
                ("CommemorationModifiers", """DELETE FROM CommemorationModifiers
                    WHERE CommemorationType='COMMEMORATION_AUTOMATON' AND ModifierId LIKE '%POLICY_SLOT_ON_DEDICATION'"""),
                ("Requirements", "UPDATE Requirements SET Inverse=1 WHERE RequirementId='REQ_CVS_LEADER_IS_ANACAONA'"),
            ):
                with self.subTest(table):
                    connection.execute(f"CREATE TEMP TABLE {table} AS SELECT * FROM main.{table}")
                    self.assertEqual(connection.execute(mutation).rowcount, 1)
                    self.assertFalse(expanded.anacaona_policies_match(connection))
                    connection.rollback()
                    connection.execute(f"DROP TABLE temp.{table}")

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private host game")
    def test_practice_bonuses_have_the_same_amount_side_and_class(self):
        db = Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve()
        with closing(sqlite3.connect(db.as_uri() + "?mode=ro&immutable=1", uri=True)) as connection:
            for key, amount, condition in [
                ("BBG_TE_KINICH_BONUS_COMBAT_MODIFIER", 4, None),
                ("BBG_TE_KINICH_MALUS_COMBAT_MODIFIER", -2, None),
                ("BBG_SWAHILI_DISTRICT_COASTAL_CITY", 25, "PLOT_IS_OR_ADJACENT_TO_COAST"),
                ("LIME_RECON_FAST", 1, "REQSET_LIME_THULE_DAVE_UNIT_IS_COLD"),
                ("LIME_RECON_STRONG", 5, "REQSET_LIME_THULE_DAVE_UNIT_IS_COLD"),
            ]:
                self.assertEqual(connection.execute("""
                    SELECT Value, SubjectRequirementSetId FROM ModifierArguments JOIN Modifiers USING(ModifierId)
                    WHERE ModifierId=? AND Name='Amount'
                """, (key,)).fetchall(), [(str(amount), condition)])
            for key, classes in [
                ("BBG_OLYMPIA_MELEE_HEAVY_CS_PER_SUZ_ABILITY", {"CLASS_MELEE", "CLASS_HEAVY_CAVALRY"}),
                ("ABIL_LIME_THULE_DAVE_BOREAL_RUGGEDNESS", {"CLASS_RECON"}),
                ("BBG_TE_KINICH_BONUS_COMBAT_ABILITY", {"CLASS_ALL_COMBAT_UNITS"}),
                ("BBG_TE_KINICH_MALUS_COMBAT_ABILITY", {"CLASS_ALL_COMBAT_UNITS"}),
            ]:
                rows = connection.execute("SELECT Tag FROM TypeTags WHERE Type=?", (key,))
                self.assertEqual({tag for tag, in rows}, classes)
            states = connection.execute("""
                SELECT ModifierId, Value, SubjectRequirementSetId FROM ModifierArguments JOIN Modifiers USING(ModifierId)
                WHERE ModifierId GLOB 'BBG_MODIFIER_OLYMPIA_SUZ_LEADER_MINOR_CIV_*' AND Name='Amount'
            """).fetchall()
            self.assertEqual(len(states), 50)
            for modifier, value, condition in states:
                self.assertEqual(value, "2")
                key = modifier.removeprefix("BBG_MODIFIER_OLYMPIA_SUZ_")
                self.assertEqual(condition, f"BBG_PLAYER_ATTACKING_IS_SUZERAIN_OF_{key}_REQUIREMENTS")
            for distance, edge, value in [("6", "MaxDistance", "6"), ("7_OR_MORE", "MinDistance", "7")]:
                self.assertEqual(connection.execute("""
                    SELECT Value FROM RequirementArguments WHERE RequirementId=? AND Name=?
                """, (f"REQUIRES_OBJECT_{distance}_TILES_FROM_CAPITAL", edge)).fetchall(), [(value,)])


if __name__ == "__main__":
    unittest.main()

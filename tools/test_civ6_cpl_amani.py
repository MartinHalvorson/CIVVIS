"""Exercise the same Amani checks used during BBG generation and host replay."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_amani as amani  # noqa: E402
import civ6_bbg_governors as governors  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
ROOT = Path(__file__).resolve().parents[1]


class Diplomat(unittest.TestCase):
    def test_titles_replace_stock_resource_grants(self):
        overlay = json.loads((ROOT / "mods/better-balanced-game/governors.json").read_text())["amani"]
        nodes = overlay["promotions"]
        self.assertIsNone(nodes["emissary"])
        self.assertIsNone(nodes["affluence"]["effects"]["luxury_resources"])
        self.assertIsNone(nodes["foreign_investor"]["effects"]["city_state_resource_access"])
        self.assertEqual(nodes["local_informants"]["requires"], ["negotiator"])
        self.assertEqual(nodes["negotiator"]["effects"], {"city_siege_immunity": 1, "garrison_strength": 5})
        self.assertEqual(nodes["affluence"]["effects"]["revealed_strategic_per_turn"], 2)
        self.assertEqual(nodes["foreign_investor"]["effects"]["favor_per_plaza_tier"], 1)
        self.assertEqual(overlay["effects"]["city_state_route_production"], 2)

    def test_a_partial_or_duplicate_defensive_grant_is_rejected(self):
        key = "BBG_GOVERNOR_PROMOTION_NEGOTIATOR"
        strength = amani.rule("PLAYER_CITIES_ADJUST_INNER_DEFENSE", Amount=5)
        guard = amani.rule("CITY_ADJUST_SIEGE_PROTECTION", Protected=1)
        self.assertEqual(amani.check(None, key, [strength, guard])["city_siege_immunity"], 1)
        for rows in ([strength], [strength, strength], [strength, guard, guard]):
            with self.assertRaisesRegex(ValueError, "changed Amani grants"):
                amani.check(None, key, rows)

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_host_requires_the_exact_route_visibility_and_plaza_conditions(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro", uri=True)) as source, \
                closing(sqlite3.connect(":memory:")) as db:
            source.backup(db)
            tree = governors.project(db, expanded=True)["amani"]
            self.assertEqual(tree["establish_turns"], 5)
            self.assertEqual(tree["effects"]["city_state_envoys"], 2)
            self.assertEqual(tree["promotions"]["puppeteer"]["effects"]["city_state_envoys_multiplier"], 2)
            for query, title in (
                ("UPDATE RequirementArguments SET Value='RESOURCE_NITER' WHERE Name='ResourceType' "
                 "AND RequirementId IN (SELECT RequirementId FROM RequirementSetRequirements "
                 "WHERE RequirementSetId='BBG_PLAYER_CAN_SEE_RESOURCE_HORSES_REQSET')", "AFFLUENCE"),
                ("UPDATE RequirementSets SET RequirementSetType='REQUIREMENTSET_TEST_ALL' "
                 "WHERE RequirementSetId='BBG_PLAYER_HAS_GOV_T2_REQSET'", "FOREIGN_INVESTOR"),
                ("DELETE FROM RequirementSetRequirements "
                 "WHERE RequirementSetId='CITY_HAS_OWN_AMANI_TRADEROUT_REQSET_BBG'", "MESSENGER"),
            ):
                with self.subTest(title=title):
                    db.execute("SAVEPOINT evidence")
                    self.assertGreater(db.execute(query).rowcount, 0)
                    with self.assertRaises(ValueError):
                        governors.effects(db, "GOVERNOR_PROMOTION_AMBASSADOR_" + title, expanded=True)
                    db.execute("ROLLBACK TO evidence")
                    db.execute("RELEASE evidence")

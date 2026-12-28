"""Keep the simulator governor trees in step with both Premier and BBG."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_governors as governors  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
OVERLAY = json.loads((bbg.OUT / "governors.json").read_text(encoding="utf-8"))


class GovernorTrees(unittest.TestCase):
    def test_bbg_removes_the_stock_rewards_and_dependencies(self):
        for name in ("pingala", "magnus"):
            self.assertEqual(OVERLAY[name]["establish_turns"], 4)
        pingala = OVERLAY["pingala"]
        self.assertIsNone(pingala["effects"]["culture_pct"])
        titles = pingala["promotions"]
        self.assertIsNone(titles["connoisseur"])
        self.assertIsNone(titles["curator"])
        self.assertIsNone(titles["grants"]["requires"])
        self.assertEqual(titles["space_initiative"]["requires"], ["campus_buildings", "domestic_trade"])
        magnus = OVERLAY["magnus"]["promotions"]
        self.assertIsNone(magnus["provision"]["effects"]["settler_no_population"])
        self.assertEqual(magnus["industrialist"]["effects"]["settler_no_population"], 1)
        self.assertIsNone(magnus["black_marketeer"]["effects"]["strategic_resource_discount_pct"])

    def test_victors_siege_and_training_effects_move_to_distinct_paths(self):
        victor = OVERLAY["victor"]
        self.assertEqual(victor["effects"]["loyalty"], 14)
        paths = victor["promotions"]
        self.assertIsNone(paths["defense_logistics"]["effects"]["city_siege_immunity"])
        self.assertEqual(paths["embrasure"]["effects"]["city_siege_immunity"], 1)
        self.assertIsNone(paths["embrasure"]["effects"]["military_free_promotion"])
        self.assertEqual(paths["arms_race_proponent"]["effects"]["military_free_promotion"], 1)
        self.assertEqual(paths["arms_race_proponent"]["requires"], ["defense_logistics"])

    def test_an_international_or_conditional_route_is_not_a_domestic_reward(self):
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE GovernorPromotionModifiers (GovernorPromotionType, ModifierId);
                CREATE TABLE Modifiers (ModifierId, ModifierType, OwnerRequirementSetId, SubjectRequirementSetId);
                CREATE TABLE ModifierArguments (ModifierId, Name, Value);
                INSERT INTO GovernorPromotionModifiers VALUES ('trade','bonus');
                INSERT INTO Modifiers VALUES
                    ('bonus','MODIFIER_SINGLE_CITY_ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS',NULL,NULL);
                INSERT INTO ModifierArguments VALUES
                    ('bonus','Domestic','true'),('bonus','Amount',3),('bonus','YieldType','YIELD_SCIENCE');
            """)
            self.assertEqual(governors.effects(db, "trade", expanded=False), {"incoming_trade_science": 3})
            db.execute("UPDATE Modifiers SET SubjectRequirementSetId='extra'")
            with self.assertRaisesRegex(ValueError, "unsupported"):
                governors.effects(db, "trade", expanded=False)
            db.execute("UPDATE Modifiers SET SubjectRequirementSetId=NULL")
            db.execute("UPDATE ModifierArguments SET Value='0' WHERE Name='Domestic'")
            with self.assertRaisesRegex(ValueError, "unsupported"):
                governors.effects(db, "trade", expanded=False)
            db.execute("UPDATE ModifierArguments SET Value='1' WHERE Name='Domestic'")
            db.execute("DELETE FROM ModifierArguments WHERE Name='Amount'")
            with self.assertRaisesRegex(ValueError, "missing Amount"):
                governors.effects(db, "trade", expanded=False)

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_the_resolved_host_gives_each_title_the_same_rewards(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            projected = governors.project(db, expanded=True)
        stock = bbg.fidelity.load_ours("governors")
        for name, row in projected.items():
            with self.subTest(governor=name):
                self.assertEqual(bbg.overlay_of(stock[name], stock[name] | row), OVERLAY[name])

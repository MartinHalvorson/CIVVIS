"""Check the Premier Emissary against the active host tree, including attached effects."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
GOV = "GOVERNOR_LIME_TEO_OWL_EMISSARY"
PROMO = "GOV_PROMO_LIME_TEO_OWL_EMISSARY_"
TITLES = {
    "ARRIVAL": None, "OUTPOST": "waka_outpost", "EXPEDITION": "peten_expedition",
    "FALL": "fall_of_jaguar_paw", "OVERSEER": "assault_on_uaxactun", "HEGEMONY": "overseer_of_kings",
}
SPEC = json.loads((ROOT / "mods/cpl-practice/governors.json").read_text())["fire_is_born"]


class Emissary(unittest.TestCase):
    def test_premier_only_and_both_paths_to_overseer(self):
        self.assertEqual(SPEC["unique_to"], "Teotihuacan")
        for path in ["data", "mods/better-balanced-game"]:
            self.assertNotIn("fire_is_born", json.loads((ROOT / path / "governors.json").read_text()))
        self.assertEqual(set(SPEC["promotions"]), set(TITLES.values()) - {None})
        both = SPEC["promotions"]["overseer_of_kings"]["requires"]
        self.assertCountEqual(both, ["fall_of_jaguar_paw", "assault_on_uaxactun"])

    @unittest.skipUnless(DATABASE, "needs the CPL gameplay database")
    def test_appointed_governor_and_promotion_paths(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            loyalty, strength, abroad, leader = db.execute("""
                SELECT IdentityPressure, TransitionStrength, AssignCityState, LeaderType
                FROM Governors JOIN LeaderTraits USING (TraitType)
                WHERE GovernorType=?
            """, (GOV,)).fetchone()
            self.assertEqual((loyalty, abroad, leader), (SPEC["effects"]["loyalty"], 1, "LEADER_LIME_TEO_OWL"))
            base, = db.execute("SELECT Value FROM GlobalParameters WHERE Name='GOVERNOR_BASE_TURNS_TO_ESTABLISH'").fetchone()
            self.assertEqual(SPEC["establish_turns"], int(base) * 100 // strength)
            self.assertFalse(db.execute("SELECT 1 FROM Governors_XP2 WHERE GovernorType=? AND AssignToMajor", (GOV,)).fetchone())
            self.assertFalse(db.execute("SELECT 1 FROM GovernorReplaces WHERE UniqueGovernorType=?", (GOV,)).fetchone())
            rows = db.execute("""
                SELECT GovernorPromotion, Level, BaseAbility FROM GovernorPromotionSets
                JOIN GovernorPromotions ON GovernorPromotion=GovernorPromotionType WHERE GovernorType=?
            """, (GOV,)).fetchall()
            self.assertCountEqual([name for name, _, _ in rows], [PROMO + title for title in TITLES])
            for name, tier, base in rows:
                key = TITLES[name.removeprefix(PROMO)]
                self.assertEqual((tier, base), (0, 1) if not key else (SPEC["promotions"][key]["tier"], 0))
                if key:
                    needs = [TITLES[prereq.removeprefix(PROMO)] for prereq, in db.execute(
                        "SELECT PrereqGovernorPromotion FROM GovernorPromotionPrereqs WHERE GovernorPromotionType=?",
                        (name,))]
                    self.assertCountEqual(needs, SPEC["promotions"][key].get("requires", [None]))

    @unittest.skipUnless(DATABASE, "needs the CPL gameplay database")
    def test_actual_effects_and_targets(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            active = []
            for title, modifier, owner in db.execute("""
                SELECT GovernorPromotionType, ModifierId, OwnerRequirementSetId
                FROM GovernorPromotionModifiers JOIN Modifiers USING (ModifierId)
                WHERE GovernorPromotionType GLOB ?
            """, (PROMO + "*",)):
                if owner == "BBG_PLAYER_IS_LEADER_MER_MARIA_THERESA_REQSET":
                    continue
                self.assertIsNone(owner)
                steps = []
                while True:
                    collection, effect, subject, once, permanent = db.execute("""
                        SELECT CollectionType, EffectType, SubjectRequirementSetId, RunOnce, Permanent
                        FROM Modifiers JOIN DynamicModifiers USING (ModifierType) WHERE ModifierId=?
                    """, (modifier,)).fetchone()
                    self.assertEqual((once, permanent), (0, 0))
                    args = dict(db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (modifier,)))
                    steps.append((collection.removeprefix("COLLECTION_"), subject))
                    if effect != "EFFECT_ATTACH_MODIFIER":
                        break
                    self.assertEqual(len(steps), 1)
                    modifier = args["ModifierId"]
                active.append((title.removeprefix(PROMO), effect.removeprefix("EFFECT_"), tuple(steps),
                               int(args["Amount"]), args.get("DistrictType")))
            owner = (("OWNER", None),)
            trade = ("COMMERCIAL_HUB", "HARBOR")
            around = (("PLAYER_CITIES", "BBG_PLOT_15_TILES_MAX_REQSET"),)
            levied = (("PLAYER_UNITS", "BBG_PLOT_10_TILES_AWAY_LEVIED_REQSET"), ("UNIT_COMBAT", None))
            favor = (("ALL_CITIES", None), ("ALL_PLAYERS", "PLAYER_IS_SUZERAIN"))
            def amount(title, field):
                return SPEC["promotions"][TITLES[title]]["effects"][field]

            self.assertCountEqual(active, [
                ("ARRIVAL", "GOVERNOR_ADJUST_CITY_TOKENS_GRANTED", owner, SPEC["effects"]["city_state_envoys"], None),
                ("ARRIVAL", "ADJUST_CITY_COMBAT_BONUS", owner, SPEC["effects"]["city_unit_defense"], None),
                ("OUTPOST", "ADJUST_DUPLICATE_INFLUENCE_TOKEN_WHEN_TRADE_ROUTE_TO", owner,
                 amount("OUTPOST", "trade_route_envoys"), None),
                *(("OUTPOST", "ADJUST_DISTRICT_PRODUCTION", around,
                   amount("OUTPOST", "nearby_commercial_district_production_pct"), "DISTRICT_" + district)
                  for district in trade),
                ("EXPEDITION", "ADJUST_CITY_INNER_DEFENSE", owner, amount("EXPEDITION", "garrison_strength"), None),
                *(("FALL", "ADJUST_BUILDING_PRODUCTION", around,
                   amount("FALL", "nearby_commercial_building_production_pct"), "DISTRICT_" + district)
                  for district in (*trade, "CITY_CENTER")),
                ("OVERSEER", "ADJUST_PLAYER_STRENGTH_MODIFIER", levied, amount("OVERSEER", "nearby_levied_unit_strength"), None),
                ("HEGEMONY", "ADJUST_PLAYER_EXTRA_FAVOR_PER_TURN", favor, amount("HEGEMONY", "suzerain_favor_per_city_state"), None),
            ])
            for key, distance in [(around[0][1], 15), (levied[0][1], 10)]:
                args = dict(db.execute("""SELECT Name, Value FROM RequirementSetRequirements
                        JOIN RequirementArguments USING (RequirementId) WHERE RequirementSetId=?""", (key,)))
                self.assertEqual({k: int(v) for k, v in args.items()}, {"MaxDistance": distance, "MinDistance": 0})
            for key, expected in [
                (around[0][1], ["PLOT_ADJACENT_TO_OWNER"]),
                (levied[0][1], ["PLOT_ADJACENT_TO_OWNER", "UNIT_IS_LEVIED"]),
                (favor[1][1], ["PLAYER_IS_SUZERAIN", "PLAYER_IS_SUZERAIN_BONUS_ENABLED", "PLAYER_IS_AT_PEACE"]),
            ]:
                checks = db.execute("""SELECT RequirementType FROM RequirementSetRequirements
                    JOIN Requirements USING (RequirementId) JOIN RequirementSets USING (RequirementSetId)
                    WHERE RequirementSetId=? AND NOT Inverse AND RequirementSetType='REQUIREMENTSET_TEST_ALL'""", (key,))
                self.assertCountEqual([k.removeprefix("REQUIREMENT_") for k, in checks], expected)

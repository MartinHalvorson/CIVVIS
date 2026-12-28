"""The overlay tool on small databases of its own, and the committed overlay."""

import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as overlay  # noqa: E402

MANIFEST = """<?xml version="1.0"?>
<Mod id="x" version="1"><InGameActions>
  <UpdateDatabase id="late"><Properties><LoadOrder>20</LoadOrder></Properties>
    <File>late.sql</File></UpdateDatabase>
  <UpdateDatabase id="early"><Criteria>XP2</Criteria>
    <Properties><LoadOrder>10</LoadOrder></Properties>
    <File>early.sql</File><File>gone.sql</File></UpdateDatabase>
  <UpdateDatabase id="option"><Criteria>SVSetting_2</Criteria>
    <Properties><LoadOrder>30</LoadOrder></Properties>
    <File>option.sql</File></UpdateDatabase>
  <UpdateText id="words"><File>words.xml</File></UpdateText>
</InGameActions></Mod>
"""


class TheModsOwnSteps(unittest.TestCase):
    def test_named_adjacencies_reach_the_actual_feature_or_improvement(self):
        ours = overlay.Ours()
        for host, key in [("FEATURE_RORAIMA", "mount_roraima"), ("FEATURE_EVEREST", "mount_everest"),
                          ("FEATURE_OASIS", "oasis"), ("IMPROVEMENT_PYRAMID", "nubian_pyramid")]:
            column = "AdjacentFeature" if host.startswith("FEATURE") else "AdjacentImprovement"
            source = overlay.fidelity.adjacency_source({column: host})
            self.assertEqual(source, key)
            self.assertTrue(ours.write("Adjacency", "campus", f"{source}_science", 1))
            self.assertEqual(ours.file("districts")["campus"]["adjacency"][key], {"science": 1})
        self.assertTrue(ours.write("Adjacency", "campus", "matterhorn_science", 1))

    def test_run_in_load_order_without_the_optional_ones(self):
        with tempfile.TemporaryDirectory() as folder:
            mod = Path(folder)
            (mod / overlay.MANIFEST).write_text(MANIFEST)
            (mod / "early.sql").write_text("UPDATE Units SET Cost = 50;\n")
            (mod / "late.sql").write_text(
                "-- a comment; with a semicolon\nUPDATE Units\nSET Cost = Cost + 1;"
            )
            (mod / "option.sql").write_text("DELETE FROM Units;")
            stock, out = mod / "stock.sqlite", mod / "out.sqlite"
            with sqlite3.connect(stock) as database:
                database.execute("create table Units (UnitType text, Cost int)")
                database.execute("insert into Units values ('UNIT_WARRIOR', 40)")
            database.close()

            self.assertEqual([name for name, _ in overlay.steps(mod)], ["early", "late"])
            self.assertEqual(overlay.run_mod(mod, stock, out), 2)
            cost = lambda path: sqlite3.connect(path).execute("select Cost from Units").fetchall()
            self.assertEqual(cost(out), [(51,)])
            self.assertEqual(cost(stock), [(40,)], "the game's own file is only read")

            (mod / "late.sql").write_text("UPDATE Nowhere SET Cost = 1;")
            with self.assertRaisesRegex(SystemExit, "late.sql: no such table"):
                overlay.run_mod(mod, stock, out)


class WhatChanged(unittest.TestCase):
    def test_only_the_mods_own_changes_count(self):
        before = {"a": {"cost": 10, "tech": "x"}, "b": {"cost": 5}, "gone": {"cost": 1}}
        after = {"a": {"cost": 12.0}, "b": {"cost": 5}, "new": {"cost": 2}}
        self.assertEqual(
            list(overlay.changes(before, after)), [("a", "cost", 12), ("a", "tech", None)]
        )
        self.assertIn(("gone", "cost", None), list(overlay.changes(before, after, True)))
        self.assertIn(("new", "cost", 2), list(overlay.changes(before, after, True)))

    def test_the_mods_own_cards_are_named_like_the_games(self):
        database = overlay.fidelity.Database()
        database.tables.update({
            "Policies": {1: {"PolicyType": "BBG_MODERN_DRILL"}, 2: {"PolicyType": "POLICY_AGOGE"}},
            "PolicyModifiers": {1: {"PolicyType": "BBG_POLICY_SIEGE", "ModifierId": "BBG_X"}},
            "ObsoletePolicies": {
                1: {"PolicyType": "POLICY_AGOGE", "ObsoletePolicy": "BBG_POLICY_SIEGE"},
                2: {"PolicyType": "BBG_POLICY_SIEGE"},
            },
        })
        overlay.name_new_cards(database)
        self.assertEqual(
            [list(rows.values()) for rows in database.tables.values() if rows],
            [
                [{"PolicyType": "POLICY_MODERN_DRILL"}, {"PolicyType": "POLICY_AGOGE"}],
                [{"PolicyType": "POLICY_SIEGE", "ModifierId": "BBG_X"}],
                [{"PolicyType": "POLICY_AGOGE", "ObsoletePolicy": "POLICY_SIEGE"},
                 {"PolicyType": "POLICY_SIEGE"}],
            ],
        )


class WhoseRuleItIs(unittest.TestCase):
    """CIVVIS seats Pericles for Greece and Frederick Barbarossa for Germany."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "game.sqlite"
        leaders = {
            "PERICLES": "GREECE", "GORGO": "GREECE", "BARBAROSSA": "GERMANY",
            "LUDWIG": "GERMANY", "PETER_GREAT": "RUSSIA", "HOJO": "JAPAN",
        }
        with sqlite3.connect(self.path) as database:
            database.executescript(
                "create table CivilizationLeaders (LeaderType, CivilizationType);"
                "create table LeaderTraits (LeaderType, TraitType);"
                "create table CivilizationTraits (CivilizationType, TraitType);"
                "create table ExcludedAdjacencies (YieldChangeId, TraitType);"
                "insert into CivilizationTraits values ('CIVILIZATION_JAPAN', 'JAPAN');"
            )
            for leader, civ in leaders.items():
                database.execute(
                    "insert into CivilizationLeaders values (?, ?)",
                    (f"LEADER_{leader}", f"CIVILIZATION_{civ}"),
                )
                database.execute(
                    "insert into LeaderTraits values (?, ?)", (f"LEADER_{leader}", leader)
                )
            excluded = {
                "Not_Gorgo": ["GORGO"], "Not_Pericles": ["PERICLES"], "Not_Japan": ["JAPAN"],
                "Only_Hojo": ["PERICLES", "GORGO", "BARBAROSSA", "LUDWIG", "PETER_GREAT"],
            }
            for rule, traits in excluded.items():
                database.executemany(
                    "insert into ExcludedAdjacencies values (?, ?)",
                    [(rule, trait) for trait in traits],
                )
        database.close()

    def test_a_leaders_own_bonus_goes_to_the_leader_who_is_seated(self):
        rules = [
            ("DISTRICT_ACROPOLIS", "Not_Gorgo"), ("DISTRICT_ACROPOLIS", "Not_Pericles"),
            ("DISTRICT_CAMPUS", "Not_Japan"), ("DISTRICT_CAMPUS", "Only_Hojo"),
            ("DISTRICT_CAMPUS", "Everybody"),
        ]
        database = overlay.fidelity.Database()
        database.tables["District_Adjacencies"] = {
            rule: {"DistrictType": rule[0], "YieldChangeId": rule[1]} for rule in rules
        }
        overlay.drop_rules_for_others(database, self.path, overlay.Ours())
        self.assertEqual(
            sorted(database.tables["District_Adjacencies"]),
            [("DISTRICT_ACROPOLIS", "Not_Gorgo"), ("DISTRICT_CAMPUS", "Everybody"),
             ("DISTRICT_CAMPUS", "Not_Japan")],
        )

    def test_an_ability_the_mod_moves_to_another_leader_goes(self):
        def database(*rows):
            made = overlay.fidelity.Database()
            made.tables["TraitModifiers"] = {
                row: {"TraitType": row[0], "ModifierId": row[1]} for row in rows
            }
            return made

        # Gorgo has something in the game itself, and the mod gives each of
        # these leaders one thing more. Pericles has the seat.
        had = [("GORGO", "KILLS"), ("JAPAN", "HALF_PRICE")]
        moved = [("GORGO", "MOVED"), ("PERICLES", "MOVED"), ("PETER_GREAT", "OWN"),
                 ("JAPAN", "OWN"), ("NOBODYS_TRAIT", "OWN")]
        modded = database(*had, *moved)
        overlay.drop_abilities_moved_to_others(
            modded, database(*had), self.path, overlay.Ours()
        )
        self.assertEqual(set(modded.tables["TraitModifiers"]), {*had, *moved[1:]})

    def test_names_are_matched_whichever_is_longer(self):
        with sqlite3.connect(self.path) as database:
            find = lambda civ, name: overlay.seated_leader(database, civ, name)
            self.assertEqual(find("Germany", "Frederick Barbarossa"), "LEADER_BARBAROSSA")
            self.assertEqual(find("Russia", "Peter"), "LEADER_PETER_GREAT")
            with self.assertRaisesRegex(SystemExit, "which leader is Otto"):
                find("Germany", "Otto")
        database.close()


class ModifiersTakenAway(unittest.TestCase):
    def test_a_government_keeps_the_modifiers_it_still_has(self):
        name = "SYNTHETIC_TECHNOCRACY_TOURISM_PENALTY"
        for held, left in (((), None), ((("GOVERNMENT_SYNTHETIC_TECHNOCRACY", name),), [name])):
            ours = overlay.Ours()
            for card in ours.file("policies").values():
                card.pop("modifiers", None)
            database = overlay.fidelity.Database()
            database.tables["GovernmentModifiers"] = {key: {} for key in held}
            database.tables["PolicyModifiers"] = {}
            overlay.drop_modifiers_taken_away(database, ours)
            entry = ours.file("governments")["synthetic_technocracy"]
            have = entry.get("modifiers")
            self.assertEqual(have and [modifier.upper() for modifier in have], left)


class HappinessLevels(unittest.TestCase):
    def levels(self, unhappy):
        database = overlay.fidelity.Database()
        rows = {"ECSTATIC": (5, 16), "REVOLT": (None, -40), "UNHAPPY": unhappy}
        database.tables["Happinesses"] = {
            (name,): {
                "HappinessType": f"HAPPINESS_{name}", "MinimumAmenityScore": floor,
                "GrowthModifier": rate, "NonFoodYieldModifier": rate,
            }
            for name, (floor, rate) in rows.items()
        }
        overlay.drop_level_above_ecstatic(database)
        return sorted(name for name, in database.tables["Happinesses"])

    def test_a_level_over_ecstatic_with_its_rates_goes(self):
        self.assertEqual(self.levels((8, 16)), ["ECSTATIC", "REVOLT"])
        self.assertEqual(self.levels((-4, -20)), ["ECSTATIC", "REVOLT", "UNHAPPY"])

    def test_one_with_rates_of_its_own_does_not_go_quietly(self):
        with self.assertRaisesRegex(SystemExit, "HAPPINESS_UNHAPPY has rates of its own"):
            self.levels((8, 25))

    def test_the_constants_and_the_levels_have_a_file(self):
        ours = overlay.Ours()
        self.assertTrue(ours.write("GlobalParameters", "COMBAT_BASE_DAMAGE", "value", 30))
        self.assertFalse(ours.write("GlobalParameters", "CITY_GROWTH_THRESHOLD", "value", 9))
        self.assertTrue(ours.write("Happinesses", "happy", "yields", 8))
        self.assertTrue(ours.remove("Happinesses", "unhappy"))
        self.assertFalse(ours.remove("Maps", "duel"))
        self.assertEqual(
            overlay.overlay_of(ours.shipped["parameters"], ours.files["parameters"]),
            {"combat_base_damage": 30, "happiness": {"happy": {"yields": 8}, "unhappy": None}},
        )


class WrittenOurWay(unittest.TestCase):
    def test_steel_uses_one_set_of_renaissance_walls(self):
        row = {"TechnologyType": "TECH_STEEL", "BoostClass": "BOOST_TRIGGER_HAVE_X_BUILDINGS",
               "BuildingType": "BUILDING_STAR_FORT", "NumItems": "0"}
        self.assertEqual(overlay.fidelity.boost_spec(row),
                         {"trigger": "building:renaissance_walls", "count": 1})
        for change, expected in (({"NumItems": "2"}, 2), ({"TechnologyType": "TECH_IRON_WORKING"}, 0),
                                 ({"BuildingType": "BUILDING_LIBRARY"}, 0)):
            self.assertEqual(overlay.fidelity.boost_spec(row | change)["count"], expected)
        self.assertIsNone(overlay.reason("Boosts", "steel", "count"))

    def test_future_cost_rows_preserve_both_the_base_and_the_draw(self):
        rows = json.loads((overlay.OUT / "techs.json").read_text())
        original = json.loads((overlay.fidelity.REPO / "data/techs.json").read_text())
        for node in ("advanced_ai", "advanced_power_cells", "cybernetics",
                     "predictive_systems", "seasteads", "smart_materials"):
            self.assertIsNone(overlay.reason("Technologies", node, "cost"))
            self.assertEqual(rows[node], {"cost": 2310})
            self.assertEqual(original[node]["random_costs"], [2200, 2300])

    def overlay_after(self, *changes):
        ours = overlay.Ours()
        for table, entry, field, value in changes:
            self.assertTrue(ours.write(table, entry, field, value), (table, entry, field))
        return {
            name: part for name in ours.files
            if (part := overlay.overlay_of(ours.shipped[name], ours.files[name]))
        }

    def test_each_table_goes_to_its_own_place(self):
        # The game counts an improvement's Housing in halves; a Farm has one.
        self.assertEqual(
            self.overlay_after(
                ("Units", "warrior", "strength", 24),
                ("Adjacency", "campus", "neighborhood_science", 1),
                ("Adjacency", "commercial_hub", "river_gold", 1),
                ("Districts", "campus", "plunder", ["science", 20]),
                ("Improvements", "farm", "housing", 2),
                ("Boosts", "craftsmanship", "count", 2),
                ("Wonders", "oxford_university", "flat_only", None),
                ("GoodyHuts", "survivors/add_pop", "min_turn", 20),
            ),
            {
                "units": {"warrior": {"strength": 24}},
                "districts": {
                    "campus": {
                        "adjacency": {"neighborhood": {"science": 1}}, "plunder_amount": 20,
                    },
                    "commercial_hub": {"adjacency": {"river": {"gold": 1}}},
                },
                "improvements": {"farm": {"housing": 1}},
                "civics": {"craftsmanship": {"boost": {"count": 2}}},
                "wonders": {"oxford_university": {"hills": None}},
                "goody_huts": {"survivors": {"add_pop": {"min_turn": 20}}},
            },
        )

    def test_an_ability_is_written_where_it_is_and_goes_when_nobody_has_it(self):
        self.assertEqual(
            self.overlay_after(
                ("Abilities", "abilities/anti_spear", "value", 10),
                ("Abilities", "abilities/unit_weak_when_defending", "value", 0),
                ("Abilities", "policies/bastions/effects/city_ranged", "value", 0),
                ("Abilities", "great_people/tupac_amaru/gifts/unit", "value", "infantry"),
            ),
            {
                "abilities": {"anti_spear": 10, "unit_weak_when_defending": 0},
                "policies": {"bastions": {"effects": {"city_ranged": None}}},
                "great_people": {"tupac_amaru": {"gifts": {"unit": "infantry"}}},
            },
        )

    def noted(self):
        """Ours with the mod's own cards, which a run has before the notes."""
        ours = overlay.Ours()
        for path in overlay.NOTES:
            if path.startswith("policies/"):
                ours.file("policies").setdefault(path.rpartition("/")[2], {"effects": {}})
        return ours

    def test_a_new_card_needs_words_of_its_own(self):
        ours = self.noted()
        ours.file("policies")["brand_new"] = {"effects": {}}
        self.assertEqual(
            overlay.rewrite_notes(ours, {"policies/siege/new", "policies/brand_new/new"}),
            ["policies/brand_new"],
        )

    def test_a_note_does_not_keep_the_games_number(self):
        ours = self.noted()
        limes = "policies/limes/effects/wall_production_pct"
        strategos = "policies/strategos/effects/great_general_points"
        self.assertEqual(overlay.rewrite_notes(ours, {limes}), [])
        self.assertIn("+50%", ours.file("policies")["limes"]["note"])
        self.assertRegex(ours.file("policies")["strategos"]["note"], r"\d")
        self.assertEqual(
            overlay.rewrite_notes(self.noted(), {limes, strategos}), ["policies/strategos"]
        )

    def test_the_mod_can_forbid_neighbours_and_change_appeal(self):
        class Plots:
            def rows(self, table):
                assert table == "Improvements"
                return [{"ImprovementType": "IMPROVEMENT_PYRAMID",
                         "OnePerCity": "1", "SameAdjacentValid": "0", "Appeal": "0"},
                        {"ImprovementType": "IMPROVEMENT_OUTBACK_STATION", "Appeal": "1"}]

        rows = overlay.improvement_sites(Plots())
        self.assertEqual(rows["nubian_pyramid"], {
            "one_per_city": True, "same_adjacent_valid": False, "adjacent_appeal": 0,
        })
        self.assertTrue(rows["outback_station"]["same_adjacent_valid"])
        before = {name: {"one_per_city": False, "same_adjacent_valid": True, "adjacent_appeal": 0}
                  for name in rows}
        self.assertEqual(self.overlay_after(*(
            ("Improvements", name, field, value)
            for name, field, value in overlay.changes(before, rows)
        )), {"improvements": {
            "nubian_pyramid": {"one_per_city": True, "same_adjacent_valid": False},
            "outback_station": {"effects": {"adjacent_appeal": 1}},
        }})

    def test_extra_improvement_grants_do_not_leave_the_stock_unlocks_on_the_cards(self):
        ours = overlay.Ours()
        self.assertEqual(overlay.write_improvement_grants(ours), 10)
        rows = overlay.overlay_of(ours.shipped["improvements"], ours.files["improvements"])
        course = rows["golf_course"]["effects"]
        self.assertEqual(course["amenity"], 1)
        self.assertEqual(course["amenity_after_guilds"], 1)
        self.assertEqual(course["adjacent_entertainment_complex_amenity"], 1)
        self.assertIsNone(course["housing_after_globalization"])
        self.assertEqual(course["housing_after_urbanization"], 1)
        self.assertEqual(course["adjacent_city_center_gold"], 1)
        self.assertEqual(rows["geothermal_plant"]["effects"], {
            "power": 3, "power_after_synthetic_materials": 3,
        })
        self.assertIsNone(rows["mission"]["effects"]["science_after_cultural_heritage"])
        self.assertIsNone(rows["stepwell"]["effects"]["food_after_professional_sports"])

    def test_a_grant_can_move_to_another_technology(self):
        moved = self.overlay_after(
            ("ImprovementUpgrades", "steel", "lumber_mill_production", None),
            ("ImprovementUpgrades", "ballistics", "lumber_mill_production", 1),
        )["tree_effects"]["techs"]
        self.assertEqual(moved["steel"]["lumber_mill_production"], None)
        self.assertEqual(moved["ballistics"], {"lumber_mill_production": 1})

    def test_the_resort_and_nationalism_replace_the_stock_sources(self):
        boost = overlay.fidelity.boost_spec({
            "BoostClass": "BOOST_TRIGGER_LAND_UNIT_LEVEL", "NumItems": "3",
        })
        self.assertEqual(boost, {"trigger": "land_unit_level", "count": 3})
        changes = [
            ("Boosts", "nationalism", field, value) for field, value in boost.items()
        ] + [
            ("Improvements", "seaside_resort", "tourism_from", "gold"),
            ("Improvements", "seaside_resort", "min_appeal", 2),
        ]
        for table, entry, field, _ in changes:
            self.assertIsNone(overlay.reason(table, entry, field))
        self.assertEqual(self.overlay_after(*changes), {
            "civics": {"nationalism": {"boost": boost}},
            "improvements": {"seaside_resort": {
                "min_appeal": 2, "effects": {"appeal_tourism": None, "gold_tourism": 1},
            }},
        })

    def test_wall_strength_requires_the_correct_tiers_and_major_leader_trait(self):
        modifier = "ALL_CIV_WALL_BASTION_REFIX_MODIFIER_BBG"
        tables = {
            "TraitModifiers": {("major", modifier): {
                "TraitType": "TRAIT_LEADER_MAJOR_CIV", "ModifierId": modifier,
            }},
            "Modifiers": {(modifier,): {
                "ModifierType": "MODIFIER_PLAYER_CITIES_ADJUST_OUTER_DEFENSE",
                "SubjectRequirementSetId": "ancient",
            }},
            "ModifierArguments": {(modifier, "Amount"): {"Value": "-1"}},
            "RequirementSets": {("ancient",): {"RequirementSetType": "REQUIREMENTSET_TEST_ALL"}},
            "RequirementSetRequirements": {("ancient", "test"): {
                "RequirementSetId": "ancient", "RequirementId": "test",
            }},
            "Requirements": {("test",): {"RequirementType": "REQUIREMENT_CITY_HAS_BUILDING"}},
            "RequirementArguments": {("test", "BuildingType"): {"Value": "BUILDING_WALLS"}},
        }
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE Buildings(BuildingType, OuterDefenseStrength, OuterDefenseHitPoints);
            INSERT INTO Buildings VALUES ('BUILDING_WALLS', 1, 75), ('BUILDING_CASTLE', 6, 75),
                ('BUILDING_STAR_FORT', 3, 75), ('BUILDING_TSIKHE', 3, 100);
            CREATE TABLE BuildingPrereqs(Building, PrereqBuilding);
            INSERT INTO BuildingPrereqs VALUES ('BUILDING_CASTLE', 'BUILDING_WALLS'),
                ('BUILDING_STAR_FORT', 'BUILDING_CASTLE');
            CREATE TABLE BuildingReplaces(CivUniqueBuildingType, ReplacesBuildingType);
            INSERT INTO BuildingReplaces VALUES ('BUILDING_TSIKHE', 'BUILDING_WALLS');
        """)
        self.assertTrue(overlay.wall_defense_matches(db, tables))
        for key in ("TraitModifiers", "RequirementArguments", "ModifierArguments"):
            self.assertFalse(overlay.wall_defense_matches(db, {**tables, key: {}}), key)
        for change in (
            "UPDATE Buildings SET OuterDefenseStrength = 3 WHERE BuildingType = 'BUILDING_WALLS'",
            "INSERT INTO BuildingPrereqs VALUES ('BUILDING_TSIKHE', 'BUILDING_CASTLE')",
            "UPDATE BuildingReplaces SET ReplacesBuildingType = 'BUILDING_STAR_FORT'",
        ):
            db.execute(change)
            self.assertFalse(overlay.wall_defense_matches(db, tables), change)
            db.rollback()

    def test_advanced_ai_upgrade_requires_the_robot_tag_and_its_promotion(self):
        grant, bonus = "GDR_AA_DEFENSE_UPGRADE", "GDR_AA_DEFENSE"
        promotion, tag = "PROMOTION_GDR_AA_DEFENSE", "CLASS_GIANT_DEATH_ROBOT"
        tables = {
            "TechnologyModifiers": {("TECH_ADVANCED_AI", grant): {
                "TechnologyType": "TECH_ADVANCED_AI", "ModifierId": grant,
            }},
            "UnitPromotionModifiers": {(promotion, bonus): {
                "UnitPromotionType": promotion, "ModifierId": bonus,
            }},
            "TypeTags": {("UNIT_GIANT_DEATH_ROBOT", tag): {}},
            "Modifiers": {
                (grant,): {"ModifierType": "MODIFIER_PLAYER_UNITS_GRANT_PROMOTION",
                           "SubjectRequirementSetId": "robot"},
                (bonus,): {"ModifierType": "MODIFIER_SINGLE_UNIT_ADJUST_ANTI_AIR_STRENGTH_MODIFIER"},
            },
            "ModifierArguments": {
                (grant, "PromotionType"): {"Value": promotion}, (bonus, "Amount"): {"Value": "20"},
            },
            "RequirementSets": {("robot",): {"RequirementSetType": "REQUIREMENTSET_TEST_ALL"}},
            "RequirementSetRequirements": {("robot", "test"): {
                "RequirementSetId": "robot", "RequirementId": "test",
            }},
            "Requirements": {("test",): {"RequirementType": "REQUIREMENT_UNIT_TAG_MATCHES"}},
            "RequirementArguments": {("test", "Tag"): {"Value": tag}},
        }
        self.assertTrue(overlay.robot_air_defense_matches(tables))
        for key in ("TechnologyModifiers", "UnitPromotionModifiers", "RequirementArguments", "TypeTags"):
            self.assertFalse(overlay.robot_air_defense_matches({**tables, key: {}}), key)
        tables["ModifierArguments"][bonus, "Amount"]["Value"] = "40"
        self.assertFalse(overlay.robot_air_defense_matches(tables))

    def test_huszar_grants_must_cover_each_minor_and_replace_the_alliance_bonus(self):
        leader, ability = "LEADER_MINOR_CIV_GENEVA", "ABILITY_HUSZAR"
        grant = "BBG_MODIFIER_HUSZAR_SUZ_" + leader
        tables = {
            "TypeTags": {(u, "CLASS_HUSZAR"): {} for u in (ability, "UNIT_HUNGARY_HUSZAR")},
            "UnitAbilityModifiers": {(ability, grant): {}},
            "Modifiers": {(grant,): {"ModifierType": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH",
                                     "SubjectRequirementSetId": "suzerain"}},
            "ModifierArguments": {(grant, "Amount"): {"Value": "2"}},
            "RequirementSets": {("suzerain",): {"RequirementSetType": "REQUIREMENTSET_TEST_ALL"}},
            "RequirementSetRequirements": {("suzerain", "test"): {
                "RequirementSetId": "suzerain", "RequirementId": "test",
            }},
            "Requirements": {("test",): {"RequirementType": "REQUIREMENT_PLAYER_IS_SUZERAIN_OF_X"}},
            "RequirementArguments": {("test", "LeaderType"): {"Value": leader}},
        }
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "units.sqlite"
            db = sqlite3.connect(path)
            try:
                db.executescript("""
                    CREATE TABLE UnitAbilities(UnitAbilityType, Inactive);
                    INSERT INTO UnitAbilities VALUES('ABILITY_HUSZAR', 0);
                    CREATE TABLE Civilizations(CivilizationType, StartingCivilizationLevelType);
                    INSERT INTO Civilizations VALUES('Geneva', 'CIVILIZATION_LEVEL_CITY_STATE');
                    CREATE TABLE CivilizationLeaders(CivilizationType, LeaderType);
                    INSERT INTO CivilizationLeaders VALUES('Geneva', 'LEADER_MINOR_CIV_GENEVA');
                """)
                self.assertTrue(overlay.huszar_matches(tables, path))
                old = (ability, "HUSZAR_ALLIES_COMBAT_BONUS")
                tables["UnitAbilityModifiers"][old] = {}
                self.assertFalse(overlay.huszar_matches(tables, path))
                del tables["UnitAbilityModifiers"][old]
                tables["RequirementArguments"]["test", "LeaderType"]["Value"] = "LEADER_MINOR_CIV_KUMASI"
                self.assertFalse(overlay.huszar_matches(tables, path))
                tables["RequirementArguments"]["test", "LeaderType"]["Value"] = leader
                db.execute("INSERT INTO Civilizations VALUES('Kumasi', 'CIVILIZATION_LEVEL_CITY_STATE')")
                db.execute("INSERT INTO CivilizationLeaders VALUES('Kumasi', 'LEADER_MINOR_CIV_KUMASI')")
                db.commit()
                self.assertFalse(overlay.huszar_matches(tables, path))
            finally:
                db.close()

    def test_tiger_grant_requires_both_an_attack_and_an_adjacent_target(self):
        unit, ability = "UNIT_CHINESE_CROUCHING_TIGER", "ABILITY_TIGER_ADJACENCY_DAMAGE_CPLMOD"
        modifier = "TIGER_ADJACENCY_DAMAGE"
        tables = {
            "TypeTags": {(key, "CLASS_CROUCHING_TIGER"): {} for key in (unit, ability)},
            "UnitAbilityModifiers": {(ability, modifier): {}},
            "Modifiers": {(modifier,): {"ModifierType": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH",
                                         "SubjectRequirementSetId": "both"}},
            "ModifierArguments": {(modifier, "Amount"): {"Value": "7"}},
            "RequirementSets": {("both",): {"RequirementSetType": "REQUIREMENTSET_TEST_ALL"}},
            "Requirements": {
                ("attack",): {"RequirementType": "REQUIREMENT_PLAYER_IS_ATTACKING"},
                ("near",): {"RequirementType": "REQUIREMENT_PLOT_ADJACENT_TO_OWNER"},
            },
            "RequirementSetRequirements": {
                ("both", key): {"RequirementSetId": "both", "RequirementId": key}
                for key in ("attack", "near")
            },
            "RequirementArguments": {("near", "MinDistance"): {"Value": "0"}},
        }
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "units.sqlite"
            db = sqlite3.connect(path)
            try:
                db.execute("CREATE TABLE UnitReplaces(CivUniqueUnitType, ReplacesUnitType)")
                db.execute("CREATE TABLE UnitAbilities(UnitAbilityType, Inactive)")
                db.execute("INSERT INTO UnitAbilities VALUES (?, 0)", (ability,))
                db.commit()
                self.assertFalse(overlay.tiger_matches(tables, path))
                db.execute("INSERT INTO UnitReplaces VALUES (?, 'UNIT_CROSSBOWMAN')", (unit,))
                db.commit()
            finally:
                db.close()
            self.assertTrue(overlay.tiger_matches(tables, path))
            for lost in ("attack", "near"):
                row = tables["RequirementSetRequirements"].pop(("both", lost))
                self.assertFalse(overlay.tiger_matches(tables, path))
                tables["RequirementSetRequirements"]["both", lost] = row
            tables["UnitAbilityModifiers"].clear()
            self.assertFalse(overlay.tiger_matches(tables, path))

    def test_the_league_raider_replaces_the_courser_and_only_keeps_the_new_grants(self):
        unit, ability = "UNIT_MAPUCHE_MALON_RAIDER", "ABILITY_MAPUCHE_MALON_RAIDER"
        promotion, movement = "BBG_MALON_RAIDER_FREE_PROMOTION", "BBG_MALON_MOV_FLAT_TERRAIN"
        tables = {
            "TypeTags": {(key, "CLASS_MAPUCHE_MALON_RAIDER"): {} for key in (unit, ability)},
            "UnitAbilityModifiers": {(ability, key): {} for key in (movement, promotion)},
            "Modifiers": {
                (movement,): {"ModifierType": "MODIFIER_PLAYER_UNIT_ADJUST_MOVEMENT",
                              "SubjectRequirementSetId": "flat"},
                (promotion,): {"ModifierType": "MODIFIER_PLAYER_UNIT_ADJUST_GRANT_EXPERIENCE"},
            },
            "ModifierArguments": {
                (movement, "Amount"): {"Value": "1"}, (promotion, "Amount"): {"Value": "-1"},
            },
            "Requirements": {("hills",): {"RequirementType": "REQUIREMENT_PLOT_IS_HILLS", "Inverse": "1"}},
            "RequirementSetRequirements": {
                ("flat", "hills"): {"RequirementSetId": "flat", "RequirementId": "hills"},
            },
            "RequirementArguments": {}, "RequirementSets": {},
        }
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "units.sqlite"
            db = sqlite3.connect(path)
            try:
                db.execute("CREATE TABLE UnitReplaces (CivUniqueUnitType, ReplacesUnitType)")
                db.execute("CREATE TABLE UnitAbilities (UnitAbilityType, Inactive)")
                db.execute("INSERT INTO UnitAbilities VALUES (?, 0)", (ability,))
                db.commit()
                self.assertFalse(overlay.malon_raider_matches(tables, path))
                db.execute("INSERT INTO UnitReplaces VALUES (?, 'UNIT_COURSER')", (unit,))
                db.commit()
            finally:
                db.close()
            self.assertTrue(overlay.malon_raider_matches(tables, path))
            tables["UnitAbilityModifiers"][ability, "MALON_RAIDER_LESS_MOVEMENT_PILLAGE"] = {}
            self.assertFalse(overlay.malon_raider_matches(tables, path))
            del tables["UnitAbilityModifiers"][ability, "MALON_RAIDER_LESS_MOVEMENT_PILLAGE"]
            tables["Requirements"]["hills",]["Inverse"] = "0"
            self.assertFalse(overlay.malon_raider_matches(tables, path))

    def test_railroads_need_iron_alone_and_the_plantation_grant_excludes_hills(self):
        bonus = "BBG_PLANTATION_PROD_FLAT_TILE"
        tables = {
            "Modifiers": {(bonus,): {
                "ModifierType": "MODIFIER_SINGLE_PLOT_ADJUST_PLOT_YIELDS",
                "SubjectRequirementSetId": "flat",
            }},
            "ModifierArguments": {
                (bonus, "YieldType"): {"Value": "YIELD_PRODUCTION"},
                (bonus, "Amount"): {"Value": "1"},
            },
            "Requirements": {("hill",): {"RequirementType": "REQUIREMENT_PLOT_IS_HILLS", "Inverse": "1"}},
            "RequirementSets": {}, "RequirementArguments": {},
            "RequirementSetRequirements": {
                ("flat", "hill"): {"RequirementSetId": "flat", "RequirementId": "hill"},
            },
        }
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "league.sqlite"
            db = sqlite3.connect(path)
            try:
                db.executescript("""
                    CREATE TABLE Routes_XP2(RouteType, BuildOnlyWithUnit, BuildWithUnitChargeCost, PrereqTech);
                    INSERT INTO Routes_XP2 VALUES('ROUTE_RAILROAD', 1, 0, 'TECH_SCIENTIFIC_THEORY');
                    CREATE TABLE Route_ResourceCosts(RouteType, ResourceType, BuildWithUnitCost);
                    INSERT INTO Route_ResourceCosts VALUES('ROUTE_RAILROAD', 'RESOURCE_IRON', 1);
                    CREATE TABLE ImprovementModifiers(ImprovementType, ModifierId);
                    INSERT INTO ImprovementModifiers VALUES('IMPROVEMENT_PLANTATION', 'BBG_PLANTATION_PROD_FLAT_TILE');
                """)
                self.assertTrue(overlay.plantation_and_railroad_match(tables, path))
                tables["Requirements"]["hill",]["Inverse"] = "0"
                self.assertFalse(overlay.plantation_and_railroad_match(tables, path))
                tables["Requirements"]["hill",]["Inverse"] = "1"
                db.execute("UPDATE Routes_XP2 SET PrereqTech='TECH_STEAM_POWER'")
                db.commit()
                self.assertFalse(overlay.plantation_and_railroad_match(tables, path))
                db.execute("UPDATE Routes_XP2 SET PrereqTech='TECH_SCIENTIFIC_THEORY'")
                db.execute("INSERT INTO Route_ResourceCosts VALUES('ROUTE_RAILROAD', 'RESOURCE_COAL', 1)")
                db.commit()
                self.assertFalse(overlay.plantation_and_railroad_match(tables, path))
            finally:
                db.close()

    def test_marshes_and_both_wonders_have_to_pay_both_yields(self):
        features = ("FEATURE_MARSH", "FEATURE_PANTANAL", "FEATURE_UBSUNUR_HOLLOW")
        tables = {
            "Modifiers": {
                (f"ETEMENANKI_{source}_MARSH",): {"SubjectRequirementSetId": "marsh"}
                for source in ("SCIENCE", "PRODUCTION")
            },
            "ModifierArguments": {},
            "RequirementSets": {("marsh",): {"RequirementSetType": "REQUIREMENTSET_TEST_ANY"}},
            "RequirementSetRequirements": {
                ("marsh", f): {"RequirementSetId": "marsh", "RequirementId": f}
                for f in features
            },
            "Requirements": {
                (f,): {"RequirementType": "REQUIREMENT_PLOT_FEATURE_TYPE_MATCHES"}
                for f in features
            },
            "RequirementArguments": {(f, "FeatureType"): {"Value": f} for f in features},
        }
        self.assertTrue(overlay.marsh_wonders_match(tables))
        tables["RequirementArguments"]["FEATURE_PANTANAL", "FeatureType"]["Value"] = "FEATURE_FOREST"
        self.assertFalse(overlay.marsh_wonders_match(tables))

    def test_tokugawa_only_earns_the_two_attached_trade_bonuses(self):
        tables = {key: {} for key in (
            "TraitModifiers", "Modifiers", "ModifierArguments", "Requirements",
            "RequirementArguments", "RequirementSetRequirements", "RequirementSets",
        )}
        trait = "TRAIT_LEADER_TOKUGAWA"
        for resource, unlock, requirement, key, value in (
            ("SCIENCE", "EDUCATION", "REQUIREMENT_PLAYER_HAS_TECHNOLOGY", "TechnologyType", "TECH_EDUCATION"),
            ("CULTURE", "HUMANISM", "REQUIREMENT_PLAYER_HAS_CIVIC", "CivicType", "CIVIC_HUMANISM"),
        ):
            base = f"TOKUGAWA_POSITIVE_DOMESTIC_{resource}_DISTRICTS"
            bonus = f"BBG_{base}_{unlock}"
            for name in (base, bonus):
                tables["TraitModifiers"][trait, name] = {}
                tables["Modifiers"][name,] = {
                    "ModifierType": "MODIFIER_PLAYER_ADJUST_TRADE_ROUTE_YIELD_PER_SPECIALTY_DISTRICT_FOR_DOMESTIC",
                }
                tables["ModifierArguments"][name, "Amount"] = {"Value": "0.5"}
                tables["ModifierArguments"][name, "YieldType"] = {"Value": "YIELD_" + resource}
            tables["Modifiers"][bonus,]["OwnerRequirementSetId"] = unlock
            tables["RequirementSetRequirements"][unlock, unlock] = {
                "RequirementSetId": unlock, "RequirementId": unlock,
            }
            tables["Requirements"][unlock,] = {"RequirementType": requirement}
            tables["RequirementArguments"][unlock, key] = {"Value": value}
        gold = "TOKUGAWA_POSITIVE_DOMESTIC_GOLD_DISTRICTS"
        tables["Modifiers"][gold,] = {}
        self.assertTrue(overlay.tokugawa_routes_match(tables))
        tables["TraitModifiers"][trait, gold] = {}
        self.assertFalse(overlay.tokugawa_routes_match(tables))
        del tables["TraitModifiers"][trait, gold]
        tables["RequirementArguments"]["HUMANISM", "CivicType"]["Value"] = "CIVIC_DRAMA_POETRY"
        self.assertFalse(overlay.tokugawa_routes_match(tables))

    def test_lautaro_needs_the_kill_amounts_and_the_attached_encampment_bonus(self):
        trait = "TRAIT_LEADER_LAUTARO_ABILITY"
        kill = "TRAIT_DIMINISH_LOYALTY_IN_ENEMY_CITY"
        giver = "BBG_LAUTARO_ENCAMPMENT_APPEAL_GIVER"
        appeal = "BBG_LAUTARO_ENCAMPMENT_APPEAL_MODIFIER"
        tables = {
            "TraitModifiers": {(trait, name): {} for name in (kill, giver)},
            "Modifiers": {
                (kill,): {"ModifierType": "MODIFIER_PLAYER_ADJUST_POST_COMBAT_LOYALTY"},
                (giver,): {"ModifierType": "MODIFIER_PLAYER_CITIES_ATTACH_MODIFIER"},
                (appeal,): {"ModifierType": "MODIFIER_SINGLE_CITY_ADJUST_CITY_APPEAL",
                            "SubjectRequirementSetId": "city"},
            },
            "ModifierArguments": {
                (kill, "Amount"): {"Value": "-15"}, (kill, "AdditionalGoldenAge"): {"Value": "-15"},
                (kill, "AffectLocal"): {"Value": "false"}, (giver, "ModifierId"): {"Value": appeal},
                (appeal, "Amount"): {"Value": "1"},
            },
            "RequirementSets": {},
            "RequirementSetRequirements": {
                ("city", "fort"): {"RequirementSetId": "city", "RequirementId": "fort"},
            },
            "Requirements": {("fort",): {"RequirementType": "REQUIREMENT_CITY_HAS_DISTRICT"}},
            "RequirementArguments": {("fort", "DistrictType"): {"Value": "DISTRICT_ENCAMPMENT"}},
        }
        self.assertTrue(overlay.lautaro_matches(tables))
        for key in ((kill, "Amount"), (kill, "AdditionalGoldenAge"), (giver, "ModifierId")):
            arg = tables["ModifierArguments"][key]
            before, arg["Value"] = arg["Value"], "-20"
            self.assertFalse(overlay.lautaro_matches(tables))
            arg["Value"] = before
        tables["RequirementArguments"]["fort", "DistrictType"]["Value"] = "DISTRICT_CAMPUS"
        self.assertFalse(overlay.lautaro_matches(tables))

    def test_leader_religion_grants_have_matching_recipients_and_amounts(self):
        price = "HOLY_ORDER_MISSIONARY_DISCOUNT_MODIFIER"
        tables = {
            "TraitModifiers": {("TRAIT_LEADER_EL_ESCORIAL", price): {}},
            "Beliefs": {("a",): {"BeliefType": "a", "BeliefClassType": "BELIEF_CLASS_FOLLOWER"}},
            "BeliefModifiers": {},
            "Modifiers": {(price,): {"ModifierType": "MODIFIER_PLAYER_CITIES_ADJUST_UNIT_PURCHASE_COST"}},
            "ModifierArguments": {
                (price, "Amount"): {"Value": "25"}, (price, "UnitType"): {"Value": "UNIT_MISSIONARY"},
            },
            "RequirementSets": {},
            "RequirementSetRequirements": {
                (r, r): {"RequirementSetId": r, "RequirementId": r} for r in ("follows", "leader")
            },
            "Requirements": {
                ("follows",): {"RequirementType": "REQUIREMENT_CITY_FOLLOWS_RELIGION"},
                ("leader",): {"RequirementType": "REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES"},
            },
            "RequirementArguments": {("leader", "LeaderType"): {"Value": "LEADER_MVEMBA"}},
        }
        for resource, amount in (("GOLD", "1"), ("CULTURE", "0.2")):
            grant = f"BBG_KONGO_{resource}_PER_POPULATION_CONVERTED"
            child = grant + "_MODIFIER"
            tables["BeliefModifiers"]["a", grant] = {}
            tables["Modifiers"][grant,] = {
                "ModifierType": "MODIFIER_ALL_CITIES_ATTACH_MODIFIER",
                "SubjectRequirementSetId": "follows",
            }
            tables["Modifiers"][child,] = {
                "ModifierType": "MODIFIER_SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION",
                "SubjectRequirementSetId": "leader",
            }
            tables["ModifierArguments"][grant, "ModifierId"] = {"Value": child}
            tables["ModifierArguments"][child, "Amount"] = {"Value": amount}
            tables["ModifierArguments"][child, "YieldType"] = {"Value": "YIELD_" + resource}
        self.assertTrue(overlay.leader_beliefs_match(tables))
        for key, value in [((price, "Amount"), "30"), ((price, "UnitType"), "UNIT_APOSTLE"),
                           ((child, "Amount"), "2")]:
            with self.subTest(key=key):
                args = tables["ModifierArguments"]
                old = args[key]
                args[key] = {"Value": value}
                self.assertFalse(overlay.leader_beliefs_match(tables))
                args[key] = old
        tables["BeliefModifiers"].pop(("a", grant))
        self.assertFalse(overlay.leader_beliefs_match(tables))

    def test_recon_grants_must_follow_the_correct_promotions(self):
        sentry, spyglass = "PROMOTION_SENTRY", "PROMOTION_SPYGLASS"
        sight, moves = "SPYGLASS_BONUS_SIGHT", "BBG_PROMOTION_ENDURANCE"
        woods = "SENTRY_SEE_THROUGH_FEATURES"
        tables = {
            "UnitPromotions": {(p,): {"PromotionClass": "PROMOTION_CLASS_RECON"}
                               for p in (sentry, spyglass)},
            "UnitPromotionModifiers": {
                (p, m): {"UnitPromotionType": p, "ModifierId": m} for p, m in (
                    (sentry, woods), (sentry, sight), (spyglass, moves),
                )
            },
            "Modifiers": {
                (woods,): {"ModifierType": "MODIFIER_PLAYER_UNIT_ADJUST_SEE_THROUGH_FEATURES"},
                (sight,): {"ModifierType": "MODIFIER_PLAYER_UNIT_ADJUST_SIGHT"},
                (moves,): {"ModifierType": "MODIFIER_PLAYER_UNIT_ADJUST_MOVEMENT"},
            },
            "ModifierArguments": {
                (woods, "CanSee"): {"Value": "true"},
                (sight, "Amount"): {"Value": "1"}, (moves, "Amount"): {"Value": "2"},
            },
            "RequirementSetRequirements": {},
        }
        self.assertTrue(overlay.recon_promotions_match(tables))
        tables["ModifierArguments"][woods, "CanSee"]["Value"] = "0"
        self.assertFalse(overlay.recon_promotions_match(tables))
        tables["ModifierArguments"][woods, "CanSee"]["Value"] = "1"
        self.assertTrue(overlay.recon_promotions_match(tables))
        extra = tables["UnitPromotionModifiers"]
        extra[spyglass, sight] = {"UnitPromotionType": spyglass, "ModifierId": sight}
        self.assertFalse(overlay.recon_promotions_match(tables))
        del extra[spyglass, sight]
        tables["ModifierArguments"][moves, "Amount"]["Value"] = "1"
        self.assertFalse(overlay.recon_promotions_match(tables))
        tables["ModifierArguments"][moves, "Amount"]["Value"] = "2"
        tables["UnitPromotions"][sentry,]["PromotionClass"] = "PROMOTION_CLASS_MELEE"
        self.assertFalse(overlay.recon_promotions_match(tables))

    def test_the_city_purchase_replaces_the_direct_grant_only_for_followers(self):
        grant, child = "ALLOW_WARRIOR_MONKS", overlay.MONKS_CITY
        tables = {
            "Modifiers": {
                (grant,): {"ModifierType": "MODIFIER_ALL_CITIES_ATTACH_MODIFIER",
                           "SubjectRequirementSetId": "followers"},
                (child,): {"ModifierType": "MODIFIER_CITY_ENABLE_UNIT_FAITH_PURCHASE"},
            },
            "ModifierArguments": {
                (grant, "ModifierId"): {"Value": child},
                (child, "Tag"): {"Value": "CLASS_WARRIOR_MONK"},
            },
            "RequirementSets": {},
            "RequirementSetRequirements": {
                ("followers", "city"): {"RequirementSetId": "followers", "RequirementId": "city"},
            },
            "Requirements": {("city",): {"RequirementType": "REQUIREMENT_CITY_FOLLOWS_RELIGION"}},
            "RequirementArguments": {},
        }
        self.assertTrue(overlay.monks_purchase_matches(tables))
        del tables["Modifiers"][child,]
        self.assertFalse(overlay.monks_purchase_matches(tables))

    def test_the_league_projects_bireme_and_either_engineer_building(self):
        ours = overlay.Ours()
        before = {
            "phoenicia_bireme": {"strength": 35},
            "military_engineer": {"requires_building": "armory"},
        }
        after = {
            "phoenicia_bireme": {"strength": 39},
            "military_engineer": {"requires_building": "barracks or stable"},
        }
        for snapshot in (before, after):
            overlay.unit_prerequisites({}, snapshot, {})
        for name, field, value in overlay.changes(before, after):
            self.assertTrue(ours.models("Units", name))
            self.assertIsNone(overlay.reason("Units", name, field))
            self.assertTrue(ours.write("Units", name, field, value))
        units = ours.file("units")
        self.assertEqual(units["bireme"]["strength"], 39)
        expected = ["barracks", "stable"]
        self.assertNotIn("requires_building", units["military_engineer"])
        self.assertEqual(units["military_engineer"]["requires_any_buildings"], expected)
        checked = {"military_engineer": {}}
        overlay.unit_prerequisites(checked, after, units)
        self.assertEqual(checked["military_engineer"]["requires_any_buildings"], expected)
        with self.assertRaises(ValueError):
            overlay.unit_prerequisites({}, {"phoenicia_bireme": {}, "bireme": {}}, {})

    def test_what_the_engine_cannot_say_is_refused(self):
        ours = overlay.Ours()
        self.assertFalse(ours.write("Adjacency", "campus", "unknown_feature_science", 1))
        self.assertFalse(ours.write("Boosts", "nationalism", "trigger", "?unknown"))
        self.assertFalse(ours.models("Units", "unit_not_in_the_catalogue"))
        self.assertIsNotNone(overlay.reason("Boosts", "nationalism", "percent"))
        self.assertIsNone(overlay.reason("Units", "warrior", "strength"))
        self.assertIsNone(overlay.reason("Happinesses", "happy", "growth"))

    def test_an_overlay_is_what_the_engine_merges(self):
        shipped = {"a": {"x": 1, "y": {"p": 1, "q": 2}}, "b": 3, "same": [1]}
        changed = {"a": {"x": 1, "y": {"p": 5}}, "c": 4, "same": [1]}
        part = overlay.overlay_of(shipped, changed)
        self.assertEqual(part, {"a": {"y": {"p": 5, "q": None}}, "b": None, "c": 4})
        self.assertEqual(merged(shipped, part), changed)


def merged(base: dict, part: dict) -> dict:
    out = dict(base)
    for key, value in part.items():
        if value is None:
            out.pop(key, None)
        elif isinstance(value, dict) and isinstance(out.get(key), dict):
            out[key] = merged(out[key], value)
        else:
            out[key] = value
    return out


class TheCommittedOverlay(unittest.TestCase):
    def test_changes_only_rows_civvis_has(self):
        """A row renamed in ``data/`` would leave its overlay adding a stub."""
        files = sorted(path for path in overlay.OUT.glob("*.json") if path.stem != "mod")
        self.assertGreater(len(files), 10)
        for path in files:
            shipped = json.loads((overlay.fidelity.REPO / "data" / path.name).read_text())
            part = json.loads(path.read_text())
            added = set(part) - set(shipped)
            if path.stem == "policies":
                # The mod's own cards: whole entries, not stubs of ours.
                self.assertEqual(len(added), 14)
                added = {
                    name for name in added
                    if not {"slot", "civic", "note", "effects"} <= part[name].keys()
                }
            self.assertEqual(sorted(added), [], path.name)
            self.assertNotEqual(merged(shipped, part), shipped, path.name)
            again = overlay.overlay_of(shipped, merged(shipped, part))
            self.assertEqual(overlay.text(again), path.read_text(), f"{path.name} says more than it changes")


if __name__ == "__main__":
    unittest.main()

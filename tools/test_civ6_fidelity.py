#!/usr/bin/env python3
"""The fidelity audit must know which ruleset it is reading.

⚠⚠ THE REPORT USED TO ASSERT ITS REFERENCE RATHER THAN CHECK IT. The header line
read "(Gathering Storm load order)" unconditionally, and the compiled cache
under `Cache/DebugGameplay.sqlite` is whatever ruleset the game last ran — a
session launched without the expansion leaves a vanilla database exactly where
`--cache` looks for it.

Audited against one of those on 2026-08-18, the tool reported **210 divergent
fields across 27 tables** with full confidence. Acting on that report means
editing correct Gathering Storm values to match vanilla ones — `astronomy` from
730 down to 660, `banking` from 600 to 540, and on down forty-two technologies —
after which the audit reads clean and the rules data is wrong.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_fidelity  # noqa: E402


def database_with(rows: dict[str, list[dict]]) -> civ6_fidelity.Database:
    db = civ6_fidelity.Database()
    for table, entries in rows.items():
        db.tables[table] = {(index,): row for index, row in enumerate(entries)}
    return db


def gathering_storm_database() -> civ6_fidelity.Database:
    """A reference carrying every sentinel and nothing else."""
    rows: dict[str, list[dict]] = {}
    for table, column, value in civ6_fidelity.GATHERING_STORM_SENTINELS:
        rows.setdefault(table, []).append({column: value})
    return database_with(rows)


class EveryUnitColumnHasAnAnswer(unittest.TestCase):
    """`WMDCapable` sat in an unread column, so no Bomber could carry a device."""

    def test_a_unit_without_a_strategic_resource_spends_none(self):
        """`Units_XP2` gives the Toa an amount, 5, and `Units` gives it no resource."""
        projected = civ6_fidelity.project_units(database_with({
            "Units": [
                {"UnitType": "UNIT_MAORI_TOA", "PrereqTech": "TECH_CONSTRUCTION"},
                {"UnitType": "UNIT_SWORDSMAN", "StrategicResource": "RESOURCE_IRON"},
            ],
            "Units_XP2": [
                {"UnitType": "UNIT_MAORI_TOA", "ResourceCost": "5"},
                {"UnitType": "UNIT_SWORDSMAN", "ResourceCost": "20"},
            ],
        }))
        toa, swordsman = projected["toa"], projected["swordsman"]
        self.assertEqual((toa["tech"], toa["requires_resource"], toa["resource_cost"]), ("construction", "", 0))
        self.assertEqual((swordsman["requires_resource"], swordsman["resource_cost"]), ("iron", 20))

    def test_a_unit_needs_the_building_and_not_its_unique_kinds(self):
        """Temples, Stave Churches and Prasats each have a row, and so has a wonder."""
        projected = civ6_fidelity.project_units(database_with({
            "Units": [
                {"UnitType": "UNIT_WARRIOR_MONK"}, {"UnitType": "UNIT_ENGINEER"},
                {"UnitType": "UNIT_ARCHAEOLOGIST"}, {"UnitType": "UNIT_WARRIOR"},
            ],
            "Buildings": [{"BuildingType": "BUILDING_KOTOKU_IN", "IsWonder": "1"}],
            "BuildingReplaces": [
                {
                    "CivUniqueBuildingType": "BUILDING_STAVE_CHURCH",
                    "ReplacesBuildingType": "BUILDING_TEMPLE",
                },
            ],
            "Unit_BuildingPrereqs": [
                {"Unit": f"UNIT_{unit}", "PrereqBuilding": f"BUILDING_{building}"}
                for unit, building in (
                    ("WARRIOR_MONK", "TEMPLE"), ("WARRIOR_MONK", "STAVE_CHURCH"),
                    ("WARRIOR_MONK", "KOTOKU_IN"), ("ENGINEER", "STABLE"),
                    ("ENGINEER", "BARRACKS"), ("ARCHAEOLOGIST", "MUSEUM_ARTIFACT"),
                )
            ],
        }))
        self.assertEqual(
            {name: entry["requires_building"] for name, entry in projected.items()},
            {
                "warrior_monk": "temple", "engineer": "barracks or stable",
                "archaeologist": "archaeological_museum", "warrior": None,
            },
        )

    def test_a_column_nobody_answered_for_is_reported(self):
        rows = [{"UnitType": "UNIT_X", "BrandNewRule": "1"}, {"Cost": "1"}]
        self.assertEqual(civ6_fidelity.unaccounted_unit_columns(rows), ["BrandNewRule"])

    def test_anti_air_combat_is_distinct_from_ground_strength(self):
        self.assertIn("AntiAirCombat", civ6_fidelity.UNIT_COLUMNS_PROJECTED)
        self.assertNotIn("AntiAirCombat", civ6_fidelity.UNIT_COLUMNS_NOT_AUDITED)
        units = civ6_fidelity.project_units(database_with({"Units": [
            {"UnitType": "UNIT_MOBILE_SAM", "AntiAirCombat": "125"},
            {"UnitType": "UNIT_GIANT_DEATH_ROBOT", "Combat": "140", "AntiAirCombat": "120"},
            {"UnitType": "UNIT_WARRIOR", "Combat": "20"},
        ]}))
        self.assertEqual(
            {unit: row["anti_air_strength"] for unit, row in units.items()},
            {"mobile_sam": 125, "giant_death_robot": 120, "warrior": 0},
        )
        self.assertEqual(civ6_fidelity.ours_units()["mobile_sam"]["anti_air_strength"], 100)

    def test_the_delivery_column_is_compared(self):
        self.assertIn("WMDCapable", civ6_fidelity.UNIT_COLUMNS_PROJECTED)
        self.assertIn("wmd_capable", civ6_fidelity.UNIT_DEFAULTS)

    def test_unit_cost_progression_and_must_purchase_cost_are_compared(self):
        self.assertIn("CostProgressionModel", civ6_fidelity.UNIT_COLUMNS_PROJECTED)
        self.assertIn("CostProgressionParam1", civ6_fidelity.UNIT_COLUMNS_PROJECTED)
        db = database_with({
            "Units": [
                {
                    "UnitType": "UNIT_MISSIONARY",
                    "Cost": "75",
                    "MustPurchase": "1",
                    "CostProgressionModel": "COST_PROGRESSION_PREVIOUS_COPIES",
                    "CostProgressionParam1": "6",
                },
                {
                    "UnitType": "UNIT_TRADER",
                    "Cost": "40",
                    "CostProgressionModel": "COST_PROGRESSION_GAME_PROGRESS",
                    "CostProgressionParam1": "400",
                },
            ]
        })
        projected = civ6_fidelity.project_units(db)
        self.assertEqual(projected["missionary"]["cost"], 75)
        self.assertEqual(projected["missionary"]["cost_per_copy"], 6)
        self.assertEqual(projected["missionary"]["cost_progression_max_pct"], 0)
        self.assertEqual(projected["trader"]["cost"], 40)
        self.assertEqual(projected["trader"]["cost_per_copy"], 0)
        self.assertEqual(projected["trader"]["cost_progression_max_pct"], 400)


class TheReferenceIsChecked(unittest.TestCase):
    def test_a_gathering_storm_reference_is_accepted(self):
        self.assertEqual(
            civ6_fidelity.missing_gathering_storm_rows(gathering_storm_database()), [])

    def test_a_vanilla_reference_is_named_and_refused(self):
        """The real failure: 68 technologies and not one expansion row."""
        vanilla = database_with({
            "Technologies": [{"TechnologyType": "TECH_WRITING"}],
            "Civics": [{"CivicType": "CIVIC_CODE_OF_LAWS"}],
            "Units": [{"UnitType": "UNIT_WARRIOR"}],
        })
        missing = civ6_fidelity.missing_gathering_storm_rows(vanilla)
        self.assertEqual(len(missing), len(civ6_fidelity.GATHERING_STORM_SENTINELS))
        self.assertIn("Technologies.TECH_BUTTRESS", missing)
        self.assertEqual(
            civ6_fidelity.refuse_a_reference_from_another_ruleset(vanilla, Path("x")), 2)

    def test_the_loader_itself_refuses_a_foreign_ruleset(self):
        """⚠⚠ THE CHECK HAS TO BE IN THE DOOR, NOT BESIDE IT.

        `main` called the refusal after loading, so every other caller got
        nothing — and on 2026-08-18 an agent read the Founder-belief modifiers
        straight out of a cache that happened to hold the base game and shipped
        them as a Gathering Storm fidelity fix (#2049, reverted by #2050). The
        loader refuses now, so opening the cache at all is enough.
        """
        import sqlite3
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            empty = Path(directory) / "DebugGameplay.sqlite"
            sqlite3.connect(empty).close()
            with self.assertRaises(SystemExit) as refused:
                civ6_fidelity.load_cache_database(empty)
            self.assertEqual(refused.exception.code, 2)
            # And the deliberate escape hatch still works, so a caller that
            # genuinely wants a foreign ruleset has one clearly-named way in.
            allowed = civ6_fidelity.load_cache_database(
                empty, require_gathering_storm=False
            )
            self.assertEqual(allowed.tables, {})

    def test_the_newest_database_wins_over_the_first_path(self):
        """The old user directory outlives the move to the new one."""
        import os
        import tempfile
        import unittest.mock as mock

        with tempfile.TemporaryDirectory() as directory:
            old, new = Path(directory) / "old.sqlite", Path(directory) / "new.sqlite"
            for path, stamp in ((old, 1_678_600_000), (new, 1_797_900_000)):
                path.touch()
                os.utime(path, (stamp, stamp))
            absent = str(Path(directory) / "absent.sqlite")
            for paths in ((str(old), str(new)), (str(new), str(old)), (absent, str(new))):
                with mock.patch.object(civ6_fidelity, "CACHE_DATABASE_PATHS", paths):
                    self.assertEqual(civ6_fidelity.find_cache_database(), new)
            with mock.patch.object(civ6_fidelity, "CACHE_DATABASE_PATHS", (absent,)):
                self.assertIsNone(civ6_fidelity.find_cache_database())
            self.assertEqual(civ6_fidelity.find_cache_database(str(old)), old)
            self.assertIn("2023-03-", civ6_fidelity.written(old))

    def test_one_sentinel_is_not_enough_to_pass(self):
        """Sentinels are spread across three tables so a partial or corrupt
        reference cannot pass by carrying one of them."""
        partial = database_with({
            "Technologies": [{"TechnologyType": "TECH_BUTTRESS"}],
            "Civics": [{"CivicType": "CIVIC_CODE_OF_LAWS"}],
            "Units": [{"UnitType": "UNIT_WARRIOR"}],
        })
        self.assertNotEqual(civ6_fidelity.missing_gathering_storm_rows(partial), [])

    def test_the_sentinels_span_more_than_one_table(self):
        tables = {table for table, _, _ in civ6_fidelity.GATHERING_STORM_SENTINELS}
        self.assertGreaterEqual(len(tables), 3, tables)

    def test_the_header_no_longer_asserts_what_it_did_not_check(self):
        source = Path(civ6_fidelity.__file__).read_text(encoding="utf-8")
        self.assertNotIn('(Gathering Storm load order).")', source)
        self.assertIn("expansion sentinels", source)


class ManifestLoadOrderIsHonored(unittest.TestCase):
    def test_the_rise_and_fall_core_is_inactive_in_gathering_storm(self):
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = root / "Data"
            data.mkdir()
            for name in ("Policies", "Units", "Civics", "Expansion2"):
                (data / f"Expansion1_{name}.xml").write_text("<GameInfo/>", encoding="utf-8")
            (root / "Expansion1.modinfo").write_text(
                "<Mod><ActionCriteria>"
                "<Criteria id='old'><GameCoreInUse>Expansion1</GameCoreInUse></Criteria>"
                "<Criteria id='both' any='1'><GameCoreInUse>Expansion1</GameCoreInUse>"
                "<RuleSetInUse>RULESET_EXPANSION_1,RULESET_EXPANSION_2</RuleSetInUse>"
                "</Criteria></ActionCriteria><InGameActions>"
                "<UpdateDatabase criteria='old'><File>Data/Expansion1_Policies.xml</File>"
                "<File>Data/Expansion1_Units.xml</File></UpdateDatabase>"
                "<UpdateDatabase criteria='both'><File>Data/Expansion1_Expansion2.xml</File>"
                "<File>Data/Expansion1_Units.xml</File></UpdateDatabase>"
                "</InGameActions></Mod>",
                encoding="utf-8",
            )
            # A shared file loads once and an unlisted file still falls back.
            self.assertEqual(
                [path.name for path in civ6_fidelity.core_database_files(root)],
                ["Expansion1_Expansion2.xml", "Expansion1_Units.xml", "Expansion1_Civics.xml"],
            )

    def test_a_content_pack_overlay_follows_its_base_rows(self):
        """Lexical order would apply the update before the row it edits."""
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = root / "Data"
            data.mkdir()
            (data / "Demo_GameplayData.xml").write_text(
                "<GameInfo><Units><Row UnitType='UNIT_TEST' Maintenance='4'/>"
                "</Units></GameInfo>",
                encoding="utf-8",
            )
            (data / "Demo_Expansion2.xml").write_text(
                "<GameInfo><Units><Update><Where UnitType='UNIT_TEST'/>"
                "<Set><Maintenance>3</Maintenance></Set></Update>"
                "</Units></GameInfo>",
                encoding="utf-8",
            )
            (root / "Demo.modinfo").write_text(
                "<Mod><InGameActions>"
                "<UpdateDatabase id='base'><File>Data/Demo_GameplayData.xml</File>"
                "</UpdateDatabase>"
                "<UpdateDatabase id='xp2'><File>Data/Demo_Expansion2.xml</File>"
                "</UpdateDatabase>"
                "</InGameActions></Mod>",
                encoding="utf-8",
            )

            paths = civ6_fidelity.content_pack_database_files(root)
            self.assertEqual(
                [path.name for path in paths],
                ["Demo_GameplayData.xml", "Demo_Expansion2.xml"],
            )
            database = civ6_fidelity.Database()
            for path in paths:
                database.apply_file(path)
            self.assertEqual(
                database.tables["Units"][("UNIT_TEST",)]["Maintenance"], "3"
            )

    def test_a_file_that_only_a_game_mode_loads_is_left_out(self):
        """Dramatic Ages retires a card in a file whose name shows no mode."""
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = root / "Data"
            data.mkdir()
            for name in ("Demo_RemoveData_Expansion1.xml", "Demo_Policies.xml"):
                (data / name).write_text("<GameInfo/>", encoding="utf-8")
            (root / "Demo.modinfo").write_text(
                "<Mod><ActionCriteria>"
                "<Criteria id='Demo_Mode'><ConfigurationValueMatches>"
                "<ConfigurationId>GAMEMODE_DEMO</ConfigurationId><Value>1</Value>"
                "</ConfigurationValueMatches></Criteria>"
                "<Criteria id='Demo_XP2'><RuleSetInUse>RULESET_EXPANSION_2"
                "</RuleSetInUse></Criteria></ActionCriteria><InGameActions>"
                "<UpdateDatabase id='mode' criteria='Demo_Mode'>"
                "<File>Data/Demo_RemoveData_Expansion1.xml</File></UpdateDatabase>"
                "<UpdateDatabase id='xp2' criteria='Demo_XP2'>"
                "<File>Data/Demo_Policies.xml</File></UpdateDatabase>"
                "</InGameActions></Mod>",
                encoding="utf-8",
            )
            paths = civ6_fidelity.content_pack_database_files(root)
            self.assertEqual([path.name for path in paths], ["Demo_Policies.xml"])

    def test_an_expansion_overlay_stays_before_later_core_content(self):
        """The shipped Expansion 1 manifest makes this order intentional."""
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = root / "Data"
            data.mkdir()
            (data / "Expansion1_Expansion2.xml").write_text(
                "<GameInfo><Units><Update><Where UnitType='UNIT_TEST'/>"
                "<Set><Maintenance>3</Maintenance></Set></Update>"
                "</Units></GameInfo>",
                encoding="utf-8",
            )
            (data / "Expansion1_Units.xml").write_text(
                "<GameInfo><Units><Row UnitType='UNIT_TEST' Maintenance='4'/>"
                "</Units></GameInfo>",
                encoding="utf-8",
            )
            (root / "Expansion1.modinfo").write_text(
                "<Mod><InGameActions>"
                "<UpdateDatabase id='xp2'><File>Data/Expansion1_Expansion2.xml</File>"
                "</UpdateDatabase>"
                "<UpdateDatabase id='content'><File>Data/Expansion1_Units.xml</File>"
                "</UpdateDatabase>"
                "</InGameActions></Mod>",
                encoding="utf-8",
            )

            paths = civ6_fidelity.core_database_files(root)
            self.assertEqual(
                [path.name for path in paths],
                ["Expansion1_Expansion2.xml", "Expansion1_Units.xml"],
            )
            database = civ6_fidelity.Database()
            for path in paths:
                database.apply_file(path)
            self.assertEqual(
                database.tables["Units"][("UNIT_TEST",)]["Maintenance"], "4"
            )


class ResourcePlacementWeightsAreAudited(unittest.TestCase):
    def test_projected_resources_keep_land_and_sea_weights_distinct(self):
        database = database_with({
            "Resources": [
                {
                    "ResourceType": "RESOURCE_FISH",
                    "ResourceClassType": "RESOURCECLASS_BONUS",
                    "Frequency": "0",
                    "SeaFrequency": "23",
                },
                {
                    "ResourceType": "RESOURCE_WHALES",
                    "ResourceClassType": "RESOURCECLASS_LUXURY",
                    "Frequency": "0",
                    "SeaFrequency": "1",
                },
                {
                    "ResourceType": "RESOURCE_STONE",
                    "ResourceClassType": "RESOURCECLASS_BONUS",
                    "Frequency": "10",
                    "SeaFrequency": "0",
                },
            ]
        })

        projected = civ6_fidelity.project_resources(database)
        self.assertEqual(projected["fish"]["frequency"], 0)
        self.assertEqual(projected["fish"]["sea_frequency"], 23)
        self.assertEqual(projected["whales"]["sea_frequency"], 1)
        self.assertEqual(projected["stone"]["frequency"], 10)
        self.assertEqual(projected["stone"]["sea_frequency"], 0)


class TheVolcanoFlagIsAudited(unittest.TestCase):
    """⚠ `Features_XP2.Volcano` rides FOUR features, not one.

    The generic cone plus Vesuvius, Kilimanjaro and Eyjafjallajokull. The audit
    never read the column at all, so an engine that recognised only the feature
    named `volcano` left the three Natural Wonders dormant for good and the
    report said the Features table agreed.
    """

    def test_the_three_volcanic_natural_wonders_project_as_volcanoes(self):
        database = database_with({
            "Features": [
                {"FeatureType": "FEATURE_VOLCANO"},
                {"FeatureType": "FEATURE_VESUVIUS", "NaturalWonder": "true"},
                {"FeatureType": "FEATURE_KILIMANJARO", "NaturalWonder": "true"},
                {"FeatureType": "FEATURE_EYJAFJALLAJOKULL", "NaturalWonder": "true"},
                {"FeatureType": "FEATURE_FOREST"},
            ],
            "Features_XP2": [
                {"FeatureType": "FEATURE_VOLCANO", "Volcano": "true"},
                {"FeatureType": "FEATURE_VESUVIUS", "Volcano": "true"},
                {"FeatureType": "FEATURE_KILIMANJARO", "Volcano": "true"},
                {"FeatureType": "FEATURE_EYJAFJALLAJOKULL", "Volcano": "true"},
                {"FeatureType": "FEATURE_FOREST", "ValidForReplacement": "true"},
            ],
        })

        projected = civ6_fidelity.project_features(database)
        self.assertEqual(
            sorted(name for name, entry in projected.items() if entry["volcano"]),
            ["eyjafjallajokull", "kilimanjaro", "vesuvius", "volcano"],
        )
        self.assertFalse(projected["forest"]["volcano"])

    def test_nothing_is_built_on_a_feature_that_neither_comes_off_nor_stays(self):
        database = database_with({
            "Features": [
                {"FeatureType": "FEATURE_FOREST", "Removable": "true"},
                {"FeatureType": "FEATURE_FLOODPLAINS"},
                {"FeatureType": "FEATURE_ICE", "Impassable": "true"},
                {"FeatureType": "FEATURE_VESUVIUS", "NaturalWonder": "true"},
                {"FeatureType": "FEATURE_OASIS"},
                {"FeatureType": "FEATURE_GEOTHERMAL_FISSURE"},
            ],
            "Features_XP2": [
                {"FeatureType": "FEATURE_FLOODPLAINS", "ValidDistrictPlacement": "true"},
            ],
        })

        projected = civ6_fidelity.project_features(database)
        for column, names in (
            ("blocks_district", ["geothermal_fissure", "oasis"]),
            ("stays_under_districts", ["floodplains"]),
        ):
            self.assertEqual(
                sorted(name for name, entry in projected.items() if entry[column]), names
            )

    def test_a_reference_without_the_side_table_flags_nothing(self):
        database = database_with({"Features": [{"FeatureType": "FEATURE_VOLCANO"}]})

        self.assertFalse(civ6_fidelity.project_features(database)["volcano"]["volcano"])


class ImprovementPlacementAlternativesAreAudited(unittest.TestCase):
    def test_a_feature_can_be_an_alternative_to_hills(self):
        database = database_with({
            "Improvements": [{"ImprovementType": "IMPROVEMENT_ROCK_HEWN_CHURCH"}],
            "Improvement_ValidTerrains": [
                {
                    "ImprovementType": "IMPROVEMENT_ROCK_HEWN_CHURCH",
                    "TerrainType": "TERRAIN_PLAINS_HILLS",
                },
            ],
            "Improvement_ValidFeatures": [
                {
                    "ImprovementType": "IMPROVEMENT_ROCK_HEWN_CHURCH",
                    "FeatureType": "FEATURE_VOLCANIC_SOIL",
                },
            ],
        })

        projected = civ6_fidelity.project_improvements(database)["rock_hewn_church"]
        self.assertFalse(projected["requires_hills"])
        self.assertTrue(projected["hills_or_feature"])

    def test_hills_only_improvement_stays_hills_only(self):
        database = database_with({
            "Improvements": [{"ImprovementType": "IMPROVEMENT_HILL_FORT"}],
            "Improvement_ValidTerrains": [
                {
                    "ImprovementType": "IMPROVEMENT_HILL_FORT",
                    "TerrainType": "TERRAIN_PLAINS_HILLS",
                },
            ],
        })

        projected = civ6_fidelity.project_improvements(database)["hill_fort"]
        self.assertTrue(projected["requires_hills"])
        self.assertFalse(projected["hills_or_feature"])

    def test_resource_and_feature_are_independent_hill_alternatives(self):
        database = database_with({
            "Improvements": [{"ImprovementType": "IMPROVEMENT_MINE"}],
            "Improvement_ValidTerrains": [
                {
                    "ImprovementType": "IMPROVEMENT_MINE",
                    "TerrainType": "TERRAIN_PLAINS_HILLS",
                },
            ],
            "Improvement_ValidFeatures": [
                {
                    "ImprovementType": "IMPROVEMENT_MINE",
                    "FeatureType": "FEATURE_VOLCANIC_SOIL",
                },
            ],
            "Improvement_ValidResources": [
                {
                    "ImprovementType": "IMPROVEMENT_MINE",
                    "ResourceType": "RESOURCE_IRON",
                },
            ],
        })

        projected = civ6_fidelity.project_improvements(database)["mine"]
        self.assertFalse(projected["requires_hills"])
        self.assertFalse(projected["hills_or_resource"])
        self.assertFalse(projected["hills_or_feature"])
        self.assertTrue(projected["hills_or_resource_or_feature"])


class PolicyRosterIsStrict(unittest.TestCase):
    def test_gathering_storm_overlay_deletes_just_the_named_retirement(self):
        import tempfile

        db = civ6_fidelity.Database()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Gameplay.xml"
            path.write_text(
                """<GameInfo>
                <Units><Row UnitType="UNIT_SUPPLY_CONVOY" DOMAIN="DOMAIN_LAND"/></Units>
                <ObsoletePolicies>
                    <Row PolicyType="POLICY_CORVEE" ObsoletePolicy="POLICY_GOTHIC_ARCHITECTURE"/>
                    <Row PolicyType="POLICY_CORVEE" ObsoletePolicy="POLICY_SKYSCRAPERS"/>
                    <Row PolicyType="POLICY_NOBEL_PRIZE" ObsoletePolicy="POLICY_OTHER"/>
                    <Row PolicyType="POLICY_INSPIRATION" ObsoletePolicy="POLICY_NOBEL_PRIZE"/>
                    <Row PolicyType="POLICY_URBAN_PLANNING" ObsoletePolicy="POLICY_COLONIAL_OFFICES"/>
                    <Update>
                        <Where PolicyType="POLICY_URBAN_PLANNING" ObsoletePolicy="POLICY_COLONIAL_OFFICES"/>
                        <Set><ObsoletePolicy>POLICY_RATIONALISM</ObsoletePolicy></Set>
                    </Update>
                    <Delete><PolicyType>POLICY_NOBEL_PRIZE</PolicyType></Delete>
                </ObsoletePolicies>
                </GameInfo>""",
                encoding="utf-8",
            )
            db.apply_file(path)
        self.assertEqual(db.rows("Units"), [{"UnitType": "UNIT_SUPPLY_CONVOY", "Domain": "DOMAIN_LAND"}])
        self.assertCountEqual(db.rows("ObsoletePolicies"), [
            {"PolicyType": "POLICY_CORVEE", "ObsoletePolicy": "POLICY_GOTHIC_ARCHITECTURE"},
            {"PolicyType": "POLICY_CORVEE", "ObsoletePolicy": "POLICY_SKYSCRAPERS"},
            {"PolicyType": "POLICY_INSPIRATION", "ObsoletePolicy": "POLICY_NOBEL_PRIZE"},
            {"PolicyType": "POLICY_URBAN_PLANNING", "ObsoletePolicy": "POLICY_RATIONALISM"},
        ])

    def test_both_predecessors_belong_to_the_successor(self):
        import unittest.mock as mock

        db = database_with({
            "Policies": [
                {"PolicyType": "POLICY_" + name, "GovernmentSlotType": "SLOT_ECONOMIC"}
                for name in ("NATURAL_PHILOSOPHY", "FIVE_YEAR_PLAN", "RATIONALISM")
            ],
            "ObsoletePolicies": [
                {"PolicyType": "POLICY_NATURAL_PHILOSOPHY", "ObsoletePolicy": "POLICY_FIVE_YEAR_PLAN"},
                {"PolicyType": "POLICY_CRAFTSMEN", "ObsoletePolicy": "POLICY_FIVE_YEAR_PLAN"},
                {"PolicyType": "POLICY_URBAN_PLANNING", "ObsoletePolicy": "POLICY_RATIONALISM"},
                {"PolicyType": "POLICY_INSPIRATION", "RequiresAvailableGreatPersonClass": "GREAT_PERSON_CLASS_SCIENTIST"},
            ],
        })
        reference = civ6_fidelity.project_policies(db)
        self.assertEqual(reference["five_year_plan"]["replaces"], ["craftsmen", "natural_philosophy"])
        self.assertEqual(reference["natural_philosophy"]["replaces"], [])
        ours = {
            "natural_philosophy": {"slot": "economic"},
            "five_year_plan": {"slot": "economic", "replaces": ["natural_philosophy", "craftsmen"]},
            "rationalism": {"slot": "economic", "replaces": "urban_planning"},
        }
        with mock.patch.object(civ6_fidelity, "load_ours", return_value=ours):
            def differences():
                result = civ6_fidelity.compare("Policies", civ6_fidelity.ours_policies(), reference)
                return [(d["entry"], d["field"]) for d in result["divergences"]]

            self.assertEqual(differences(), [])
            ours["five_year_plan"]["replaces"] = "craftsmen"
            ours["natural_philosophy"]["replaces"] = "five_year_plan"
            del ours["rationalism"]["replaces"]
            self.assertEqual(differences(), [
                ("five_year_plan", "replaces"),
                ("natural_philosophy", "replaces"),
                ("rationalism", "replaces"),
            ])

    def test_a_card_tied_to_a_great_person_class_has_no_successor(self):
        import unittest.mock as mock

        db = database_with({
            "Policies": [{"PolicyType": "POLICY_INVENTION", "GovernmentSlotType": "SLOT_GREAT_PERSON"}],
            "ObsoletePolicies": [{
                "PolicyType": "POLICY_INVENTION",
                "RequiresAvailableGreatPersonClass": "GREAT_PERSON_CLASS_ENGINEER",
            }],
        })
        projected = civ6_fidelity.project_policies(db)
        self.assertEqual(projected["invention"], {
            "slot": "wildcard", "requires_great_person": "engineer", "replaces": [], "only_under": "",
        })
        ours = {"invention": {"slot": "wildcard", "requires_great_person": "scientist"}}
        with mock.patch.object(civ6_fidelity, "load_ours", return_value=ours):
            result = civ6_fidelity.compare("Policies", civ6_fidelity.ours_policies(), projected)
            self.assertEqual([d["field"] for d in result["divergences"]], ["requires_great_person"])

    def test_a_card_of_one_government_names_it(self):
        projected = civ6_fidelity.project_policies(database_with({
            "Policies": [{"PolicyType": "POLICY_NEW_DEAL"}, {"PolicyType": "POLICY_LIBERALISM"}],
            "Policy_GovernmentExclusives_XP2": [
                {"PolicyType": "POLICY_NEW_DEAL", "GovernmentType": "GOVERNMENT_DEMOCRACY"},
            ],
        }))
        self.assertEqual(projected["liberalism"]["only_under"], "")
        for held, fields in (("democracy", []), ("", ["only_under"])):
            result = civ6_fidelity.compare("Policies", {"new_deal": {"only_under": held}}, projected)
            self.assertEqual([d["field"] for d in result["divergences"]], fields)

    def test_missing_retirement_table_is_unmeasured(self):
        db = database_with({"Policies": [{"PolicyType": "POLICY_FIVE_YEAR_PLAN"}]})
        self.assertNotIn("replaces", civ6_fidelity.project_policies(db)["five_year_plan"])

    def test_a_policy_only_civvis_offers_is_a_divergence(self):
        result = civ6_fidelity.compare(
            "Policies",
            {
                "discipline": {"slot": "military"},
                "retired_card": {"slot": "wildcard"},
            },
            {"discipline": {"slot": "military"}},
        )

        self.assertEqual(result["only_ours"], ["retired_card"])
        self.assertEqual(
            result["divergences"],
            [{
                "table": "Policies",
                "entry": "retired_card",
                "field": "row",
                "ours": "present",
                "theirs": "absent",
            }],
        )

    def test_an_unmodeled_source_policy_remains_a_scope_reading(self):
        result = civ6_fidelity.compare(
            "Policies",
            {"discipline": {"slot": "military"}},
            {
                "discipline": {"slot": "military"},
                "future_card": {"slot": "wildcard"},
            },
        )

        self.assertEqual(result["only_theirs"], ["future_card"])
        self.assertEqual(result["divergences"], [])



class ImprovementTerritoryPermission(unittest.TestCase):
    def test_native_outside_permission_is_independent_of_builder_access(self):
        database = database_with({"Improvements": [
            {"ImprovementType": "IMPROVEMENT_AIRSTRIP", "CanBuildOutsideTerritory": "1"},
            {"ImprovementType": "IMPROVEMENT_MISSILE_SILO", "CanBuildOutsideTerritory": "0"},
            {"ImprovementType": "IMPROVEMENT_FARM"},
        ]})
        projected = civ6_fidelity.project_improvements(database)
        self.assertTrue(projected["airstrip"]["can_build_outside_territory"])
        self.assertFalse(projected["airstrip"]["builder_buildable"])
        self.assertFalse(projected["missile_silo"]["can_build_outside_territory"])
        self.assertFalse(projected["farm"]["can_build_outside_territory"])

    def test_rules_projection_preserves_default_restrictions(self):
        ours = civ6_fidelity.ours_improvements()
        self.assertTrue(ours["airstrip"]["can_build_outside_territory"])
        self.assertFalse(ours["airstrip"]["builder_buildable"])
        self.assertFalse(ours["farm"]["can_build_outside_territory"])
        self.assertFalse(ours["missile_silo"]["can_build_outside_territory"])

class TheDifficultyLadderIsProjected(unittest.TestCase):
    """The ladder is modifiers, start-unit rows and raid windows, not a table
    of numbers; the projection has to evaluate them the way the DLL does."""

    LADDER = [
        "DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD",
        "DIFFICULTY_PRINCE", "DIFFICULTY_KING", "DIFFICULTY_EMPEROR",
        "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY",
    ]

    def ladder_database(self) -> civ6_fidelity.Database:
        return database_with({
            "Difficulties": [{"DifficultyType": rung} for rung in self.LADDER],
            "Modifiers": [
                {"ModifierId": "HIGH_DIFFICULTY_SCIENCE_SCALING",
                 "OwnerRequirementSetId": "PLAYER_IS_HIGH_DIFFICULTY_AI"},
                {"ModifierId": "LOW_DIFFICULTY_COMBAT_SCALING",
                 "OwnerRequirementSetId": "PLAYER_IS_LOW_DIFFICULTY_HUMAN"},
                {"ModifierId": "BARBARIAN_CAMP_GOLD_SCALING",
                 "OwnerRequirementSetId": "PLAYER_IS_HUMAN"},
                {"ModifierId": "HIGH_DIFFICULTY_FREE_TECH_BOOSTS",
                 "OwnerRequirementSetId": "PLAYER_IS_HIGH_DIFFICULTY_AI"},
                {"ModifierId": "LOW_DIFFICULTY_HUMAN_MARTIAL_LAW",
                 "SubjectRequirementSetId": "PLAYER_IS_LOW_DIFFICULTY_HUMAN"},
                {"ModifierId": "HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW",
                 "SubjectRequirementSetId": "PLAYER_IS_EMPEROR_OR_ABOVE_HUMAN"},
            ],
            # The free boosts keep their definition and lose this row, as the
            # expansions ship them.
            "TraitModifiers": [
                {"TraitType": "TRAIT_LEADER_MAJOR_CIV", "ModifierId": modifier}
                for modifier in ("HIGH_DIFFICULTY_SCIENCE_SCALING",
                                 "LOW_DIFFICULTY_COMBAT_SCALING",
                                 "BARBARIAN_CAMP_GOLD_SCALING",
                                 "LOW_DIFFICULTY_HUMAN_MARTIAL_LAW",
                                 "HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW")
            ],
            "ModifierArguments": [
                {"ModifierId": "HIGH_DIFFICULTY_SCIENCE_SCALING", "Name": "Amount",
                 "Type": "LinearScaleFromDefaultHandicap", "Value": "0", "Extra": "8"},
                {"ModifierId": "LOW_DIFFICULTY_COMBAT_SCALING", "Name": "Amount",
                 "Type": "LinearScaleFromDefaultHandicap", "Value": "0", "Extra": "-1",
                 "SecondExtra": "DIFFICULTY_PRINCE"},
                {"ModifierId": "BARBARIAN_CAMP_GOLD_SCALING", "Name": "Amount",
                 "Type": "LinearScaleFromDefaultHandicap", "Value": "0", "Extra": "-5",
                 "SecondExtra": "DIFFICULTY_PRINCE"},
                {"ModifierId": "HIGH_DIFFICULTY_FREE_TECH_BOOSTS", "Name": "Amount",
                 "Type": "LinearScaleFromDefaultHandicap", "Value": "0", "Extra": "1"},
                {"ModifierId": "LOW_DIFFICULTY_HUMAN_MARTIAL_LAW", "Name": "Amount",
                 "Type": "ARGTYPE_IDENTITY", "Value": "7"},
                {"ModifierId": "HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW", "Name": "Amount",
                 "Type": "ARGTYPE_IDENTITY", "Value": "-3"},
            ],
            "Requirements": [
                {"RequirementId": "REQUIRES_HIGH_DIFFICULTY",
                 "RequirementType": "REQUIREMENT_PLAYER_HANDICAP_AT_OR_ABOVE", "Inverse": "0"},
                {"RequirementId": "REQUIRES_LOW_DIFFICULTY",
                 "RequirementType": "REQUIREMENT_PLAYER_HANDICAP_AT_OR_ABOVE", "Inverse": "1"},
                {"RequirementId": "REQUIRES_PLAYER_IS_AI",
                 "RequirementType": "REQUIREMENT_PLAYER_IS_AI"},
                {"RequirementId": "REQUIRES_EMPEROR",
                 "RequirementType": "REQUIREMENT_PLAYER_HANDICAP_AT_OR_ABOVE", "Inverse": "0"},
            ],
            "RequirementArguments": [
                {"RequirementId": "REQUIRES_HIGH_DIFFICULTY", "Name": "Handicap",
                 "Value": "DIFFICULTY_PRINCE"},
                {"RequirementId": "REQUIRES_LOW_DIFFICULTY", "Name": "Handicap",
                 "Value": "DIFFICULTY_WARLORD"},
                {"RequirementId": "REQUIRES_EMPEROR", "Name": "Handicap",
                 "Value": "DIFFICULTY_EMPEROR"},
            ],
            "RequirementSetRequirements": [
                {"RequirementSetId": "PLAYER_IS_HIGH_DIFFICULTY_AI",
                 "RequirementId": "REQUIRES_PLAYER_IS_AI"},
                {"RequirementSetId": "PLAYER_IS_HIGH_DIFFICULTY_AI",
                 "RequirementId": "REQUIRES_HIGH_DIFFICULTY"},
                {"RequirementSetId": "PLAYER_IS_LOW_DIFFICULTY_HUMAN",
                 "RequirementId": "REQUIRES_LOW_DIFFICULTY"},
                {"RequirementSetId": "PLAYER_IS_EMPEROR_OR_ABOVE_HUMAN",
                 "RequirementId": "REQUIRES_EMPEROR"},
            ],
            "MajorStartingUnits": [
                {"Unit": "UNIT_WARRIOR", "Era": "ERA_ANCIENT", "District": "DISTRICT_CITY_CENTER",
                 "Quantity": "1", "AiOnly": "1", "MinDifficulty": "DIFFICULTY_KING",
                 "DifficultyDelta": "1.0"},
                {"Unit": "UNIT_BUILDER", "Era": "ERA_ANCIENT", "District": "DISTRICT_CITY_CENTER",
                 "Quantity": "1", "AiOnly": "1", "MinDifficulty": "DIFFICULTY_KING",
                 "DifficultyDelta": "0.5"},
                {"Unit": "UNIT_SETTLER", "Era": "ERA_ANCIENT", "District": "DISTRICT_CITY_CENTER",
                 "Quantity": "1", "AiOnly": "0"},
            ],
            "StartingBuildings": [
                {"Building": "BUILDING_WALLS", "Era": "ERA_ANCIENT",
                 "District": "DISTRICT_CITY_CENTER", "MinorOnly": "1",
                 "MinDifficulty": "DIFFICULTY_IMMORTAL"},
            ],
            "BarbarianAttackForces": [
                {"AttackForceType": "LowDifficultyStandardRaid",
                 "MaxTargetDifficulty": "DIFFICULTY_CHIEFTAIN", "SpawnRate": "2",
                 "MeleeTag": "CLASS_MELEE", "NumMeleeUnits": "1", "RaidingForce": "1"},
                {"AttackForceType": "StandardRaid",
                 "MinTargetDifficulty": "DIFFICULTY_WARLORD",
                 "MaxTargetDifficulty": "DIFFICULTY_EMPEROR", "SpawnRate": "2",
                 "MeleeTag": "CLASS_MELEE", "NumMeleeUnits": "2", "NumRangeUnits": "1",
                 "RaidingForce": "1"},
                {"AttackForceType": "HighDifficultyStandardRaid",
                 "MinTargetDifficulty": "DIFFICULTY_IMMORTAL", "SpawnRate": "1",
                 "MeleeTag": "CLASS_MELEE", "NumMeleeUnits": "3", "NumRangeUnits": "2",
                 "RaidingForce": "1"},
                {"AttackForceType": "CavalryRaid",
                 "MinTargetDifficulty": "DIFFICULTY_WARLORD",
                 "MaxTargetDifficulty": "DIFFICULTY_EMPEROR", "SpawnRate": "2",
                 "MeleeTag": "CLASS_LIGHT_CAVALRY", "NumMeleeUnits": "9", "RaidingForce": "1"},
            ],
        })

    def test_a_handicap_scales_linearly_off_prince(self):
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        self.assertEqual(projected["prince"]["ai_science_pct"], 8)
        self.assertEqual(projected["king"]["ai_science_pct"], 16)
        self.assertEqual(projected["deity"]["ai_science_pct"], 40)
        # Below the requirement's floor the modifier is not attached at all.
        self.assertEqual(projected["warlord"]["ai_science_pct"], 0)

    def test_a_modifier_no_trait_attaches_is_granted_to_nobody(self):
        """`Expansion1_Leaders.xml` deletes the free boosts' `TraitModifiers`
        rows and leaves their definitions in place."""
        database = self.ladder_database()
        projected = civ6_fidelity.project_difficulties(database)
        self.assertEqual({entry["ai_era_tech_boosts"] for entry in projected.values()}, {0})
        database.tables["TraitModifiers"][("base game",)] = {
            "TraitType": "TRAIT_LEADER_MAJOR_CIV",
            "ModifierId": "HIGH_DIFFICULTY_FREE_TECH_BOOSTS"}
        projected = civ6_fidelity.project_difficulties(database)
        self.assertEqual(projected["deity"]["ai_era_tech_boosts"], 4)

    def test_an_inverse_requirement_stops_below_its_rung(self):
        """`REQUIRES_LOW_DIFFICULTY` is the inverse of at-or-above Warlord, so
        Settler and Chieftain pass it and Warlord does not."""
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        self.assertEqual(projected["settler"]["human_combat_strength"], 3)
        self.assertEqual(projected["chieftain"]["human_combat_strength"], 2)
        self.assertEqual(projected["warlord"]["human_combat_strength"], 0)

    def test_camp_gold_runs_negative_above_prince(self):
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        self.assertEqual(projected["settler"]["human_camp_gold"], 15)
        self.assertEqual(projected["deity"]["human_camp_gold"], -20)

    def test_two_modifiers_share_the_garrison_field(self):
        """One row pays below Warlord and another takes from Emperor up; the
        rungs between have neither."""
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        ours = civ6_fidelity.ours_difficulties()
        for entries in (projected, ours):
            self.assertEqual(
                [entries[rung.removeprefix("DIFFICULTY_").lower()]["human_garrison_loyalty"]
                 for rung in self.LADDER],
                [7, 7, 0, 0, 0, -3, -3, -3])

    def test_start_units_floor_the_per_rung_delta(self):
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        self.assertEqual(projected["prince"]["ai_bonus_warrior"], 0)
        self.assertEqual(projected["king"]["ai_bonus_warrior"], 1)
        self.assertEqual(projected["deity"]["ai_bonus_warrior"], 4)
        self.assertEqual(projected["emperor"]["ai_bonus_builder"], 1, "1.5 Builders is one")
        self.assertEqual(projected["deity"]["ai_bonus_builder"], 2)
        self.assertNotIn("ai_bonus_settler", projected["deity"], "not an AI-only grant")
        self.assertEqual(projected["immortal"]["starting_buildings"], {"walls:minor"})
        self.assertEqual(projected["emperor"]["starting_buildings"], set())

    def test_the_raid_bands_break_at_warlord_and_immortal(self):
        projected = civ6_fidelity.project_difficulties(self.ladder_database())
        bands = {rung: entry["barb_band"] for rung, entry in projected.items()}
        self.assertEqual(bands["chieftain"], "low")
        self.assertEqual(bands["warlord"], "standard")
        self.assertEqual(bands["emperor"], "standard")
        self.assertEqual(bands["immortal"], "high")
        self.assertEqual(projected["immortal"]["barb_spawn_rate"], 1)
        self.assertEqual(projected["immortal"]["barb_raid_units"], 5)
        self.assertEqual(projected["chieftain"]["barb_raid_units"], 1,
                         "the cavalry window is not the land raid the engine bands by")

    def test_our_side_spells_the_same_bands(self):
        """The scales in data/difficulties.json map onto the shipped bands the
        way game.rs reads them, so the two sides meet on one field."""
        ours = civ6_fidelity.ours_difficulties()
        self.assertEqual(ours["chieftain"]["barb_band"], "low")
        self.assertEqual(ours["warlord"]["barb_band"], "standard")
        self.assertEqual(ours["immortal"]["barb_band"], "high")
        self.assertEqual(ours["immortal"]["barb_spawn_rate"], 1)
        self.assertEqual(ours["deity"]["human_camp_gold"], -20)


class EngineConstantsAreDiscovered(unittest.TestCase):
    def test_a_constant_under_a_shipped_name_is_found_in_the_engine(self):
        found = civ6_fidelity.ours_engine_constants()
        self.assertEqual(found["BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY"], {"value": 4})
        self.assertIn("BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP", found)

    def test_only_shared_names_are_audited(self):
        database = database_with({"GlobalParameters": [
            {"Name": "BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY", "Value": "4"},
            {"Name": "SOMETHING_THE_ENGINE_DOES_NOT_NAME", "Value": "1"},
        ]})
        ours, theirs = civ6_fidelity.audit_engine_constants(database)
        self.assertEqual(set(ours), {"BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY"})
        self.assertEqual(ours, theirs)


class TheCheckFormSkipsByName(unittest.TestCase):
    """`--check` on a machine with no database passes with a notice that says
    so; a skipped run must never read as a clean one."""

    def test_the_notice_names_the_tool_and_the_word_skipped(self):
        notice = civ6_fidelity.skip_notice()
        self.assertIn("civ6_fidelity", notice)
        self.assertIn("SKIPPED", notice)
        self.assertTrue(notice.startswith("::notice title="), "a GitHub annotation")

    def test_check_without_a_database_exits_zero(self):
        import contextlib
        import io
        import unittest.mock as mock
        stderr = io.StringIO()
        with mock.patch.object(sys, "argv", ["civ6_fidelity.py", "--check", "--max", "0",
                                             "--cache", "/nonexistent/DebugGameplay.sqlite"]):
            with contextlib.redirect_stderr(stderr):
                self.assertEqual(civ6_fidelity.main(), 0)
        self.assertIn(civ6_fidelity.SKIP_NOTICE, stderr.getvalue())


class TheWaiverFileOnlyShrinks(unittest.TestCase):
    """Thirteen on the day the ratchet was wired: nine from before, plus the
    Vampire Castle's mode-only terrain and three difficulty readings the DLL
    owns (Prince's AI at -1, Warlord's human bonuses under an inverse
    requirement). A fourteenth is a new accepted divergence, and this number
    moves only when one is retired or a new one is argued in its own PR."""

    CEILING = 13

    def test_the_waiver_count_does_not_grow(self):
        waivers = civ6_fidelity.load_waivers()
        self.assertLessEqual(len(waivers), self.CEILING)

    def test_every_waiver_gives_a_reason(self):
        import json
        path = Path(civ6_fidelity.__file__).resolve().parent / "fidelity_waivers.json"
        for entry in json.loads(path.read_text(encoding="utf-8"))["waivers"]:
            with self.subTest(entry=(entry["table"], entry["entry"], entry["field"])):
                self.assertGreater(len(entry.get("reason", "")), 40)


class PlunderAndSightAreAudited(unittest.TestCase):
    """Nine improvements paid the wrong plunder and three wonders had the wrong
    height until 2026-12-24, because neither column was compared."""

    def test_plunder_is_the_yield_and_the_amount(self):
        for kind, amount, expected in (
            ("PLUNDER_FAITH", "25", ["faith", 25]), ("NO_PLUNDER", "50", []), ("PLUNDER_NONE", "50", []), (None, None, []),
        ):
            with self.subTest(kind=kind):
                self.assertEqual(civ6_fidelity.plunder({"PlunderType": kind, "PlunderAmount": amount}), expected)

    def test_a_wrong_payout_and_a_wrong_height_are_divergences(self):
        for table, ours, name, field, wrong in (
            ("Improvements", civ6_fidelity.ours_improvements(), "moai", "plunder", ["culture", 25]),
            ("Features", civ6_fidelity.ours_features(), "chocolate_hills", "sight_through", 0),
        ):
            with self.subTest(table=table):
                shipped = {name: {field: ours[name][field]}}
                self.assertEqual(civ6_fidelity.compare(table, shipped, shipped)["divergences"], [])
                result = civ6_fidelity.compare(table, {name: {field: wrong}}, shipped)
                self.assertEqual([row["field"] for row in result["divergences"]], [field])

    def test_an_update_may_spell_its_column_in_another_case(self):
        import tempfile

        db = civ6_fidelity.Database()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Districts.xml"
            path.write_text(
                """<GameInfo><Districts>
                <Row DistrictType="DISTRICT_AERODROME" AirSlots="4"/>
                <Update><Where DistrictType="DISTRICT_AERODROME"/><Set><Airslots>2</Airslots></Set></Update>
                </Districts></GameInfo>""",
                encoding="utf-8",
            )
            db.apply_file(path)
        self.assertEqual(db.rows("Districts"), [{"DistrictType": "DISTRICT_AERODROME", "AirSlots": "2"}])


class RandomEventsAreAudited(unittest.TestCase):
    """Disasters follow `Expansion2_RandomEvents.xml` row by row (#8309)."""

    def test_a_storm_projects_its_frequencies_and_damage_rows(self):
        event = "RANDOM_EVENT_HURRICANE_CAT_4"
        db = database_with(
            {
                "RandomEvent_Frequencies": [
                    {
                        "RandomEventType": event,
                        "RealismSettingType": "REALISM_SETTING_MODERATE",
                        "OccurrencesPerGame": "15",
                    }
                ],
                "RandomEvent_Damages": [
                    {
                        "RandomEventType": event,
                        "DamageType": "DISTRICT_PILLAGED",
                        "Percentage": "15",
                        "CoastalLowlandPercentage": "100",
                    },
                    {
                        "RandomEventType": event,
                        "DamageType": "UNIT_DAMAGE_NAVAL",
                        "Percentage": "60",
                        "MinHP": "40",
                        "MaxHP": "60",
                    },
                ],
            }
        )
        row = civ6_fidelity.project_random_events(db)["hurricane:1"]
        self.assertEqual(row["per_game_moderate"], 15)
        self.assertEqual(row["district_pillaged"], 0.15)
        self.assertEqual(row["coastal_lowland_pillaged"], 1.0)
        self.assertEqual(row["naval_units"], [0.6, 40.0, 60.0])
        self.assertEqual(row["land_units"], [0.0, 0.0, 0.0])

    def test_a_flood_projects_what_it_takes_from_a_city(self):
        event = "RANDOM_EVENT_FLOOD_MAJOR"
        db = database_with(
            {
                "RandomEvent_Damages": [
                    {"RandomEventType": event, "DamageType": "POPULATION_LOSS", "Percentage": "15"},
                    {
                        "RandomEventType": event,
                        "DamageType": "CITY_GARRISON",
                        "Percentage": "100",
                        "MinHP": "30",
                        "MaxHP": "50",
                    },
                ],
            }
        )
        row = civ6_fidelity.project_random_events(db)["river_flood:2"]
        self.assertEqual(row["citizen_killed"], 0.15)
        self.assertEqual(row["city_garrison"], [1.0, 30.0, 50.0])
        self.assertEqual(row["city_walls"], [0.0, 0.0, 0.0])

    def test_the_random_events_file_is_loaded(self):
        self.assertIsNotNone(civ6_fidelity.FILE_PATTERN.match("Expansion2_RandomEvents.xml"))

    def test_the_world_congress_and_its_modifiers_are_loaded(self):
        for name in ("Expansion2_Congress.xml", "Expansion2_Modifiers.xml", "Modifiers.xml"):
            self.assertIsNotNone(civ6_fidelity.FILE_PATTERN.match(name), name)

    def test_a_table_that_compared_nothing_is_named(self):
        ours, theirs = {"flood": {"chance": 1}}, {"flood": {"chance": 1}}
        met = civ6_fidelity.compare("Met", ours, theirs)
        missed = civ6_fidelity.compare("Missed", ours, {})
        empty = civ6_fidelity.compare("Empty", {}, theirs)
        self.assertEqual(
            civ6_fidelity.tables_that_compared_nothing([met, missed, empty]), ["Missed"]
        )

    def test_every_shipped_class_reaches_the_audit(self):
        ours = civ6_fidelity.ours_random_events()
        self.assertEqual(set(ours), {
            civ6_fidelity.random_event_key(event)
            for event in civ6_fidelity.RANDOM_EVENT_CLASSES
        })
        for key, row in ours.items():
            self.assertIn("per_game_moderate", row, key)
            self.assertIn("per_game_minimal", row, key)
            kind = key.partition(":")[0]
            if kind != "drought" and kind not in civ6_fidelity.RANDOM_EVENTS_BY_RATE:
                self.assertIn("naval_units", row, key)


class TreeEffectsAreAudited(unittest.TestCase):
    def test_shipped_tree_effects_pass_structural_audit(self):
        self.assertEqual(civ6_fidelity.check_tree_effects(), [])

    def test_orphaned_or_duplicated_tree_effects_are_refused(self):
        import json
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp)
            (data / "techs.json").write_text(
                json.dumps({"sailing": {"modifiers": ["SAILING_BUNDLE"]}}),
                encoding="utf-8",
            )
            (data / "civics.json").write_text(
                json.dumps({"state_workforce": {"governor_title": 1, "repeatable": False}}),
                encoding="utf-8",
            )
            (data / "modifiers.json").write_text(
                json.dumps({"SAILING_BUNDLE": {"effects": {"embark_builders": True}}}),
                encoding="utf-8",
            )
            (data / "tree_effects.json").write_text(
                json.dumps({
                    "techs": {
                        "ghost_tech": {"naval_movement": 1},
                        "sailing": {"embark_builders": True},
                    },
                    "civics": {
                        "state_workforce": {"governor_titles": 1},
                    },
                }),
                encoding="utf-8",
            )
            problems = civ6_fidelity.check_tree_effects(data)
            self.assertEqual(len(problems), 3, problems)
            self.assertTrue(any("ghost_tech" in p for p in problems), problems)
            self.assertTrue(any("embark_builders" in p for p in problems), problems)
            self.assertTrue(any("governor_titles" in p for p in problems), problems)


if __name__ == "__main__":
    unittest.main()

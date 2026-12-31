"""The tool for the two older rule sets on small databases, and what it wrote."""

import json
import re
import sqlite3
import sys
import tempfile
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_older_rules_overlay as older  # noqa: E402
from test_civ6_bbg_overlay import merged  # noqa: E402

DATA = bbg.fidelity.REPO / "data"
FOLDERS = [older.MODS / name for name, _, _ in older.RULE_SETS.values()]
# Parameters the newest rules have without a row in ``data/``.
WITH_A_DEFAULT = {
    "strategic_resources_are_sources", *older.SWITCHES.values(),
    *(name.lower() for name in older.UNWRITTEN),
}
MODIFIERS = (
    "create table Modifiers (ModifierId text, ModifierType text,"
    " OwnerRequirementSetId text, SubjectRequirementSetId text)",
    "create table ModifierArguments (ModifierId text, Name text, Value text)",
    "create table RequirementSetRequirements (RequirementSetId text, RequirementId text)",
    "create table Requirements (RequirementId text, RequirementType text)",
    "create table RequirementArguments (RequirementId text, Name text, Value text)",
)


class SmallDatabases(unittest.TestCase):
    def database(self, name: str, *statements: str) -> Path:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = Path(folder.name) / f"{name}.sqlite"
        with sqlite3.connect(path) as database:
            for statement in statements:
                database.execute(statement)
        database.close()
        return path

    def changed(self, ours: bbg.Ours) -> dict:
        return {
            name: part for name in ours.files
            if (part := bbg.overlay_of(ours.shipped[name], ours.files[name]))
        }

    def test_a_unique_can_take_another_place(self):
        tables = [
            f"create table {table} ({unique} text, {common} text)"
            for table, unique, common, _ in older.REPLACES.values()
        ]
        stock = self.database("stock", *tables)
        before = self.database(
            "older", *tables,
            "insert into UnitReplaces values ('UNIT_MARYANNU_CHARIOT_ARCHER', 'UNIT_HEAVY_CHARIOT')",
        )
        ours = bbg.Ours()
        self.assertEqual(older.write_replaced(stock, before, ours), 1)
        self.assertEqual(
            self.changed(ours),
            {"units": {"maryannu_chariot_archer": {"replaces": "heavy_chariot"}}},
        )

    def people(self, name: str, oil: int, *more: str) -> Path:
        """A database whose Rockefeller gives ``oil`` a turn and pays for trade."""
        trade = "MODIFIER_PLAYER_CITIES_ADJUST_TRADE_ROUTE_YIELD_PER_DESTINATION_STRATEGIC_FOR_"
        return self.database(
            name,
            "create table Eras (EraType text, ChronologyIndex int)",
            "insert into Eras values ('ERA_ANCIENT', 1), ('ERA_CLASSICAL', 2), ('ERA_MEDIEVAL', 3)",
            "create table GreatPersonIndividuals (GreatPersonIndividualType text,"
            " GreatPersonClassType text, EraType text, ActionRequiresCompletedDistrictType text,"
            " ActionRequiresMilitaryUnitDomain text, ActionRequiresUnitCanGainExperience int,"
            " ActionRequiresNoMilitaryUnit int)",
            "create table Modifiers (ModifierId text, ModifierType text)",
            "create table ModifierArguments (ModifierId text, Name text, Value text)",
            "create table UnitAbilityModifiers (UnitAbilityType text, ModifierId text)",
            "create table GreatPersonIndividualActionModifiers"
            " (GreatPersonIndividualType text, ModifierId text)",
            "insert into GreatPersonIndividuals values"
            " ('GREAT_PERSON_INDIVIDUAL_JOHN_ROCKEFELLER', 'GREAT_PERSON_CLASS_MERCHANT',"
            " 'ERA_MEDIEVAL', 'DISTRICT_COMMERCIAL_HUB', null, 0, 0)",
            "insert into Modifiers values ('OIL', 'MODIFIER_SINGLE_CITY_GRANT_RESOURCE_IN_CITY'),"
            f" ('HOME', '{trade}DOMESTIC'), ('ABROAD', '{trade}INTERNATIONAL')",
            "insert into ModifierArguments values ('OIL', 'ResourceType', 'RESOURCE_OIL'),"
            f" ('OIL', 'Amount', '{oil}'), ('HOME', 'Amount', '2'), ('ABROAD', 'Amount', '2')",
            "insert into GreatPersonIndividualActionModifiers"
            " select 'GREAT_PERSON_INDIVIDUAL_JOHN_ROCKEFELLER', ModifierId from Modifiers",
            *more,
        )

    def test_a_great_person_does_what_the_rows_say(self):
        stock = self.people("stock", 3)
        ours = bbg.Ours()
        self.assertEqual(older.write_people(stock, stock, ours), (0, []))
        self.assertEqual(self.changed(ours), {})
        before = self.people(
            "older", 1,
            "insert into GreatPersonIndividuals values ('GREAT_PERSON_INDIVIDUAL_GENGHIS_KHAN',"
            " 'GREAT_PERSON_CLASS_GENERAL', 'ERA_MEDIEVAL', null, 'DOMAIN_LAND', 1, 0)",
            "insert into Modifiers values"
            " ('XP', 'MODIFIER_PLAYER_UNIT_ADJUST_UNIT_EXPERIENCE_MODIFIER'),"
            " ('ALL', 'MODIFIER_ALL_UNITS_ATTACH_MODIFIER')",
            "insert into ModifierArguments values"
            " ('XP', 'Amount', '25'), ('ALL', 'ModifierId', 'XP')",
            "insert into GreatPersonIndividualActionModifiers values"
            " ('GREAT_PERSON_INDIVIDUAL_GENGHIS_KHAN', 'ALL')",
        )
        self.assertEqual(older.write_people(stock, before, ours), (2, []))
        people = self.changed(ours)["great_people"]
        self.assertEqual(people["john_rockefeller"], {"effects": {"oil_per_turn": 1}})
        khan = people["genghis_khan"]
        self.assertEqual((khan["kind"], khan["era"], khan["effects"]), ("general", 2, {"promoted_unit_xp_pct": 25}))
        self.assertEqual(khan["retires"], {"with": "land", "promotable": True})
        # The same reading of the newest rows has to give the person we ship.
        count, wrong = older.write_people(self.people("wrong", 4), before, bbg.Ours())
        self.assertEqual(count, 2)
        self.assertIn("Gathering Storm's rows say", wrong[0])

    def test_a_great_person_without_words_is_a_problem(self):
        before = self.people(
            "older", 1, "update Modifiers set ModifierType = 'MODIFIER_SOMETHING_NEW'",
        )
        ours = bbg.Ours()
        count, wrong = older.write_people(self.people("stock", 3), before, ours)
        self.assertEqual(count, 0)
        self.assertIn("no words for", wrong[0])
        self.assertEqual(self.changed(ours), {})

    def beliefs(self, name: str, *rows: tuple[str, str, str, dict]) -> tuple[Path, object]:
        """A database of beliefs with one modifier each, and its tables as the
        audit holds them."""
        path = self.database(
            name,
            "create table Beliefs (BeliefType text, BeliefClassType text)",
            "create table BeliefModifiers (BeliefType text, ModifierID text)",
            *MODIFIERS,
            *(
                statement for belief, kind, modifier, arguments in rows for statement in (
                    f"insert into Beliefs values ('BELIEF_{belief}', 'BELIEF_CLASS_{kind}')",
                    f"insert into BeliefModifiers values ('BELIEF_{belief}', '{modifier}')",
                    f"insert into Modifiers values ('{modifier}', 'MODIFIER_PAYS', null, null)",
                    *(
                        f"insert into ModifierArguments values ('{modifier}', '{field}', '{value}')"
                        for field, value in arguments.items()
                    ),
                )
            ),
        )
        tables = {
            "Eras": {}, "Requirements": {}, "TypeTags": {},
            "Modifiers": {(modifier,): {} for _, _, modifier, _ in rows},
            "BeliefModifiers": {
                (belief, modifier): {"BeliefType": f"BELIEF_{belief}", "ModifierId": modifier}
                for belief, _, modifier, _ in rows
            },
            "ModifierArguments": {
                (modifier, field): {"Value": str(value)}
                for _, _, modifier, arguments in rows for field, value in arguments.items()
            },
        }
        return path, types.SimpleNamespace(tables=tables)

    def test_a_belief_pays_what_it_paid(self):
        stock, _ = self.beliefs(
            "stock",
            ("TITHE", "FOUNDER", "TITHE_GOLD_CITY_MODIFIER", {"Amount": 3}),
            ("HOLY_WATERS", "ENHANCER", "HOLY_WATERS_HEAL", {"Amount": 10}),
            ("SCRIPTURE", "ENHANCER", "SCRIPTURE_SPREAD", {"Amount": 25}),
        )
        before, tables = self.beliefs(
            "older",
            ("TITHE", "FOUNDER", "TITHE_GOLD_FOLLOWER_MODIFIER", {"Amount": 1, "PerXItems": 4}),
            ("CHURCH_PROPERTY", "FOUNDER", "CHURCH_PROPERTY_GOLD_CITY_MODIFIER", {"Amount": 2}),
            ("SCRIPTURE", "ENHANCER", "SCRIPTURE_SPREAD", {"Amount": 25}),
        )
        ours = bbg.Ours()
        self.assertEqual(older.write_beliefs(tables, stock, before, ours), (3, []))
        beliefs = self.changed(ours)["beliefs"]
        self.assertEqual(beliefs["enhancer"], {"holy_waters": None})
        self.assertEqual(
            beliefs["founder"]["tithe"]["effects"],
            {"gold_per_city": None, "gold_per_followers": 0.25},
        )
        self.assertEqual(beliefs["founder"]["church_property"]["effects"], {"gold_per_city": 2})

    def test_a_belief_nobody_wrote_down_is_a_problem(self):
        stock, _ = self.beliefs("stock", ("SCRIPTURE", "ENHANCER", "SPREAD", {"Amount": 25}))
        before, tables = self.beliefs("older", ("SCRIPTURE", "ENHANCER", "SPREAD", {"Amount": 20}))
        ours = bbg.Ours()
        count, wrong = older.write_beliefs(tables, stock, before, ours)
        self.assertEqual(count, 0)
        self.assertIn("enhancer/scripture", wrong[0])
        self.assertEqual(self.changed(ours), {})

    def governors(self, name: str, tree: dict) -> tuple[Path, object]:
        """A database of Governors whose titles have one modifier each, and its tables as
        the audit holds them. ``tree`` says of each title its tier, the titles that open
        it, its modifier and how much that pays."""
        named = {
            (ours, "_PROMOTION_" in theirs): theirs
            for theirs, ours in older.names_of("GOVERNOR_").items()
        }
        statements = []
        tables: dict[str, dict] = {
            name: {} for name in (
                "Eras", "Requirements", "TypeTags", "Modifiers", "ModifierArguments",
                "GovernorPromotionModifiers",
            )
        }
        for path, (tier, needs, modifier, amount) in tree.items():
            whose, _, title = path.partition("/")
            # What a Governor brings without a title goes by the Governor's name.
            kind = named[title or whose, True]
            statements += [
                "insert into GovernorPromotionSets values"
                f" ('{named[whose, False]}', '{kind}')",
                f"insert into GovernorPromotions values ('{kind}', {tier}, {int(not title)})",
                *(
                    f"insert into GovernorPromotionPrereqs values ('{kind}', '{named[need, True]}')"
                    for need in needs
                ),
                f"insert into GovernorPromotionModifiers values ('{kind}', '{modifier}')",
                f"insert into Modifiers values ('{modifier}', 'MODIFIER_PAYS', null, null)",
                f"insert into ModifierArguments values ('{modifier}', 'Amount', '{amount}')",
            ]
            tables["Modifiers"][modifier,] = {}
            tables["ModifierArguments"][modifier, "Amount"] = {"Value": str(amount)}
            tables["GovernorPromotionModifiers"][kind, modifier] = {
                "GovernorPromotionType": kind, "ModifierId": modifier,
            }
        path = self.database(
            name,
            "create table Governors (GovernorType text)",
            "create table GovernorPromotionSets (GovernorType text, GovernorPromotion text)",
            "create table GovernorPromotions"
            " (GovernorPromotionType text, Level int, BaseAbility int)",
            "create table GovernorPromotionPrereqs"
            " (GovernorPromotionType text, PrereqGovernorPromotion text)",
            "create table GovernorPromotionModifiers"
            " (GovernorPromotionType text, ModifierId text)",
            *MODIFIERS, *statements,
        )
        return path, types.SimpleNamespace(tables=tables)

    TREE = {
        "amani": (0, (), "MESSENGER", 2),
        "amani/emissary": (1, (), "EMISSARY", 2),
        "amani/local_informants": (2, ("emissary",), "INFORMANTS", 3),
        "ibrahim": (0, (), "PASHA", 20),
        "ibrahim/head_falconer": (1, (), "FALCONER", 5),
        "pingala": (0, (), "LIBRARIAN", 15),
        "pingala/connoisseur": (1, (), "CULTURE_BY_CITIZEN", 1),
        "pingala/grants": (2, ("connoisseur", "researcher"), "GRANTS", 100),
        "pingala/researcher": (1, (), "SCIENCE_BY_CITIZEN", 1),
        "victor": (0, (), "REDOUBT", 5),
        "victor/arms_race_proponent": (3, ("embrasure",), "ARMS_RACE", 30),
        "victor/defense_logistics": (1, (), "LOGISTICS", 1),
        "victor/embrasure": (
            2, ("defense_logistics", "garrison_commander"), "CITY_DEFENDER_ADJUST_ATTACKS_PER_TURN", 1,
        ),
        "victor/garrison_commander": (1, (), "GARRISON", 5),
    }

    def test_a_governor_has_the_titles_of_the_rule_set(self):
        stock, tables = self.governors("stock", self.TREE)
        ours = bbg.Ours()
        self.assertEqual(older.write_governors(tables, stock, stock, ours), (0, []))
        self.assertEqual(self.changed(ours), {})
        tree = {
            path: row for path, row in self.TREE.items()
            if not path.startswith("ibrahim")
            and path not in ("amani/local_informants", "victor/arms_race_proponent")
        }
        tree |= {
            # A new title, one that pays for something else, one that another Governor
            # had, and one that waits for less.
            "amani/prestige": (1, (), "PRESTIGE_IDENTITY_PRESSURE_TO_DOMESTIC_CITIES", 2),
            "pingala/researcher": (1, (), "RESEARCHER_FASTER_CAMPUS_BUILDING_CONSTRUCTION", 20),
            "pingala/arms_race_proponent": (3, ("grants",), "ARMS_RACE", 30),
            "victor/embrasure": (
                2, ("defense_logistics",), "CITY_DEFENDER_ADJUST_ATTACKS_PER_TURN", 1,
            ),
        }
        before, tables = self.governors("older", tree)
        self.assertEqual(older.write_governors(tables, stock, before, ours), (7, []))
        self.assertEqual(self.changed(ours), {"governors": {
            "amani": {"promotions": {
                "local_informants": None,
                "prestige": {"tier": 1, "effects": {"nearby_city_loyalty": 2}},
            }},
            "ibrahim": None,
            "pingala": {"promotions": {
                "arms_race_proponent": {
                    "tier": 3, "requires": ["grants"],
                    "effects": {"nuclear_armament_production_pct": 30},
                },
                "researcher": {"effects": {
                    "science_per_pop": None, "campus_building_production_pct": 20,
                }},
            }},
            "victor": {"promotions": {
                "arms_race_proponent": None,
                "embrasure": {
                    "requires": ["defense_logistics"],
                    "effects": {"military_free_promotion": None},
                },
            }},
        }})

    def test_a_title_nobody_wrote_down_is_a_problem(self):
        stock, _ = self.governors("stock", self.TREE)
        before, tables = self.governors(
            "older", self.TREE | {"pingala/grants": (2, ("connoisseur", "researcher"), "GRANTS", 50)},
        )
        ours = bbg.Ours()
        count, wrong = older.write_governors(tables, stock, before, ours)
        self.assertEqual((count, len(wrong)), (0, 1))
        self.assertIn("pingala/grants", wrong[0])
        self.assertEqual(self.changed(ours), {})
        # So is a tree of the newest rules that is not ours.
        drawn = self.TREE | {"pingala/grants": (3, ("researcher",), "GRANTS", 100)}
        stock, tables = self.governors("drawn", drawn)
        count, wrong = older.write_governors(tables, stock, stock, ours)
        self.assertEqual((count, len(wrong)), (0, 1))
        self.assertIn("in Gathering Storm", wrong[0])

    def ages(self, name: str, moments: list[str], *offered: tuple) -> Path:
        """A database of dedications, each with its first and last era and the modifier
        of its golden age, and of Historic Moments."""
        eras = (
            "ANCIENT CLASSICAL MEDIEVAL RENAISSANCE INDUSTRIAL MODERN ATOMIC INFORMATION FUTURE"
        ).split()
        return self.database(
            name,
            "create table Eras (EraType text, ChronologyIndex int)",
            *(f"insert into Eras values ('ERA_{era}', {at + 1})" for at, era in enumerate(eras)),
            "create table CommemorationTypes"
            " (CommemorationType text, MinimumGameEra text, MaximumGameEra text)",
            "create table CommemorationModifiers (CommemorationType text, ModifierId text)",
            "create table Moments (MomentType text)",
            *(f"insert into Moments values ('MOMENT_{moment}')" for moment in moments),
            *MODIFIERS,
            *(
                statement for kind, first, last, modifier in offered for statement in (
                    f"insert into CommemorationTypes values ('COMMEMORATION_{kind}', "
                    + ", ".join(f"'ERA_{era}'" if era else "null" for era in (first, last)) + ")",
                    f"insert into CommemorationModifiers values ('COMMEMORATION_{kind}', '{modifier}')",
                    f"insert into Modifiers values ('{modifier}', 'MODIFIER_PAYS', null, null)",
                    f"insert into ModifierArguments values ('{modifier}', 'For', '{modifier}')",
                )
            ),
        )

    def test_a_dedication_is_offered_when_it_was(self):
        stock = self.ages(
            "stock", ["DISTRICT_CONSTRUCTED_CANAL", "CITY_NEW_CONTINENT"],
            ("AUTOMATON", "INFORMATION", None, "ROBOT"),
            ("MILITARY", "INDUSTRIAL", "ATOMIC", "DRILL"),
            ("INFRASTRUCTURE", "CLASSICAL", "RENAISSANCE", "BUILD"),
        )
        ours = bbg.Ours()
        self.assertEqual(older.write_ages(stock, stock, ours), (0, []))
        before = self.ages(
            "older", ["CITY_NEW_CONTINENT"],
            ("MILITARY", "INDUSTRIAL", None, "DRILL"),
            ("INFRASTRUCTURE", "CLASSICAL", "RENAISSANCE", "BUILD"),
        )
        self.assertEqual(older.write_ages(stock, before, ours), (3, []))
        self.assertEqual(self.changed(ours), {
            "dedications": {"automaton_warfare": None, "to_arms": {"eras": [4, 8]}},
            "historic_moments": {"MOMENT_DISTRICT_CONSTRUCTED_CANAL": None},
        })
        # A golden age that brought something else has to be written down.
        one, other = (
            self.ages(modifier, [], ("INFRASTRUCTURE", "CLASSICAL", "RENAISSANCE", modifier))
            for modifier in ("BUILD", "BUY")
        )
        self.assertEqual(
            older.write_ages(one, other, bbg.Ours()),
            (0, ["the dedication monumentality does something else here"]),
        )

    def test_a_resource_is_its_sources_where_the_game_keeps_no_stock(self):
        stock = self.database("stock", "create table Resource_Consumption (x int)")
        ours = bbg.Ours()
        self.assertEqual(older.count_sources(stock, ours), 0)
        self.assertEqual(self.changed(ours), {})
        self.assertGreater(older.count_sources(self.database("older"), ours), 18)
        changed = self.changed(ours)
        self.assertEqual(changed["parameters"], {"strategic_resources_are_sources": True})
        self.assertEqual(changed["units"]["swordsman"], {"resource_cost": 1})
        self.assertNotIn("warrior", changed["units"])
        effects = changed["policies"]["resource_management"]["effects"]
        self.assertEqual(effects["one_strategic_source_is_enough"], 1)

    def test_a_system_takes_its_effects_along(self):
        first = {*older.SYSTEM_TABLES, *older.SWITCHES} - {"Eras_XP2", "RandomEvents"}
        tables = {
            "stock": {*first, *older.SYSTEMS, "Eras_XP2", "RandomEvents", "Resolutions"},
            "older": first,
            "oldest": set(),
        }
        tables = {
            name: self.database(name, *(f"create table {table} (x int)" for table in sorted(those)))
            for name, those in tables.items()
        }
        ours = bbg.Ours()
        self.assertEqual(older.drop_systems(tables["stock"], ours), 0)
        self.assertGreater(older.drop_systems(tables["older"], ours), 40)
        parameters = ours.file("parameters")
        self.assertEqual((ours.file("disasters"), parameters["world_congress"]), ({}, {}))
        self.assertEqual(parameters["meteor_showers_per_game"], [0] * 5)
        self.assertEqual(parameters["reactor_accidents_per_game"], [0] * 5)
        self.assertGreater(len(ours.file("governors")), 5)
        self.assertGreater(len(ours.file("historic_moments")), 100)
        self.assertFalse({"loyalty", "emergencies"} & parameters.keys())
        self.assertIs(parameters["trade_routes_lengthen_by_era"], False)
        self.assertGreater(older.drop_systems(tables["oldest"], ours), 100)
        self.assertEqual((parameters["loyalty"], parameters["emergencies"]), (False, False))
        self.assertEqual(ours.file("historic_moments"), {})
        keys = {
            key for file in older.SYSTEM_FILES for entry in ours.file(file).values()
            if isinstance(entry, dict) for key in entry.get("effects", {})
        }
        self.assertEqual({key for key in keys if "loyalty" in key or "co2" in key}, set())
        self.assertIn("governor_titles", keys)
        self.assertEqual((ours.file("governors"), ours.file("dedications")), ({}, {}))
        titles = [name for name, civic in ours.file("civics").items() if civic.get("governor_title")]
        self.assertEqual(titles, [])

    def test_a_name_leaves_the_lists_it_stands_in(self):
        ours = bbg.Ours()
        shipped = ours.file("districts")["entertainment_complex"]["excludes"]
        self.assertIn("water_park", shipped)
        del ours.file("districts")["water_park"]
        self.assertGreater(older.drop_names(ours), 0)
        self.assertNotIn(
            "water_park", ours.file("districts")["entertainment_complex"].get("excludes", [])
        )

    def test_a_feature_that_came_later_is_no_site_before(self):
        table = "create table Improvement_ValidFeatures (ImprovementType text, FeatureType text)"
        row = "insert into Improvement_ValidFeatures values ('IMPROVEMENT_LUMBER_MILL', '{}')"
        woods, jungle = row.format("FEATURE_FOREST"), row.format("FEATURE_JUNGLE")
        ours = bbg.Ours()
        newest = self.database("newest", table, woods, jungle)
        self.assertEqual(older.drop_late_sites(newest, ours), 0)
        self.assertEqual(older.drop_late_sites(self.database("older", table, woods), ours), 1)
        self.assertEqual(
            self.changed(ours),
            {"improvements": {"lumber_mill": {"feature_after_civic": {"jungle": None}}}},
        )


class WhatItWrote(unittest.TestCase):
    def rules(self, folder: Path) -> dict[str, dict]:
        """Every rule file as the engine has it under this rule set."""
        rules = {}
        for path in sorted(DATA.glob("*.json")):
            part = folder / path.name
            rules[path.stem] = json.loads(path.read_text(encoding="utf-8"))
            if part.is_file():
                rules[path.stem] = merged(
                    rules[path.stem], json.loads(part.read_text(encoding="utf-8"))
                )
        return rules

    def test_each_file_says_what_it_changes_and_no_more(self):
        for folder in FOLDERS:
            files = sorted(path for path in folder.glob("*.json") if path.stem != "mod")
            self.assertGreater(len(files), 20)
            for path in files:
                shipped = json.loads((DATA / path.name).read_text(encoding="utf-8"))
                part = json.loads(path.read_text(encoding="utf-8"))
                changed = merged(shipped, part)
                self.assertNotEqual(changed, shipped, path.name)
                self.assertEqual(
                    bbg.text(bbg.overlay_of(shipped, changed)), path.read_text(encoding="utf-8"),
                    path.name,
                )
                added = set(part) - set(shipped) - WITH_A_DEFAULT
                if path.stem == "projects":
                    self.assertEqual(len(added), 3, "the three parts of a colony on Mars")
                    added = set()
                if path.stem == "policies":
                    # Cards the newest rules retired: whole rows.
                    added = {name for name in added if not {"slot", "civic"} <= part[name].keys()}
                if path.stem == "great_people":
                    added = {name for name in added if not {"kind", "era", "cost"} <= part[name].keys()}
                self.assertEqual(sorted(added), [], path.name)

    def test_the_engine_takes_what_the_newest_game_has_where_no_file_says(self):
        source = bbg.fidelity.REPO / "crates/civvis-rules/src/rules/parameters.rs"
        taken = re.findall(
            r'default = "newest::<(\d+)>"\)\]\n    pub (\w+): f64,', source.read_text(encoding="utf-8")
        )
        self.assertEqual({name.upper(): int(value) for value, name in taken}, older.UNWRITTEN)

    def test_the_engine_holds_every_file(self):
        source = (bbg.fidelity.REPO / "crates/civvis-rules/src/rules.rs").read_text(encoding="utf-8")
        for folder in FOLDERS:
            held = re.search(rf'overlay_files!\(\s*"{folder.name}",([^)]*)\)', source)[1]
            self.assertEqual(
                sorted(re.findall(r'"(\w+)"', held)),
                sorted(path.stem for path in folder.glob("*.json") if path.stem != "mod"),
            )

    def test_the_trees_and_the_space_race_are_whole(self):
        for folder in FOLDERS:
            rules = self.rules(folder)
            techs, civics, projects = rules["techs"], rules["civics"], rules["projects"]
            self.assertEqual((len(techs), len(civics)), (68, 51))
            for tree in (techs, civics):
                for name, node in tree.items():
                    self.assertLessEqual(set(node.get("requires", ())), set(tree), name)
            parts = {name for name in projects if name.startswith("launch_mars_")}
            self.assertEqual(
                parts,
                {"launch_mars_habitation", "launch_mars_hydroponics", "launch_mars_reactor"},
            )
            for part in parts:
                self.assertEqual(projects[part]["requires"], ["launch_moon_landing"])
                self.assertIn(projects[part]["tech"], techs)
            for later in ("exoplanet_expedition", "lagrange_laser_station", "launch_mars_colony"):
                self.assertNotIn(later, projects)

    def test_beliefs_are_those_of_the_rule_set(self):
        for folder in FOLDERS:
            beliefs = self.rules(folder)["beliefs"]
            self.assertEqual(
                [len(beliefs[kind]) for kind in ("pantheon", "founder", "follower", "enhancer")],
                [24, 9, 9, 9],
            )
            for gone in ("holy_waters", "sacred_places", "goddess_of_fire"):
                self.assertFalse(any(gone in kind for kind in beliefs.values()), gone)
            for path, (_, effects) in older.BELIEFS.items():
                kind, name = path.split("/")
                paid = beliefs[kind][name]["effects"]
                if paid or path not in older.WITHOUT_NUMBERS:
                    self.assertEqual(set(paid), set(effects), path)

    def test_governors_are_those_of_the_rule_set(self):
        rules = self.rules(older.MODS / "rise-and-fall")
        governors = rules["governors"]
        self.assertEqual(
            {name: len(governor["promotions"]) for name, governor in governors.items()},
            {"amani": 5, "liang": 5, "magnus": 5, "moksha": 5, "pingala": 5, "reyna": 5, "victor": 5},
        )
        # Every title is one the running game can be asked for, by one name.
        known = older.names_of("GOVERNOR_PROMOTION_").values()
        for name, governor in governors.items():
            titles = governor["promotions"]
            self.assertLessEqual(set(titles), set(known), name)
            for title, row in titles.items():
                needs = row.get("requires", [])
                self.assertEqual(bool(needs), row["tier"] > 1, title)
                for need in needs:
                    self.assertLess(titles[need]["tier"], row["tier"], title)
        for path, effects in older.TITLES.items():
            whose, _, title = path.partition("/")
            row = governors[whose]["promotions"][title] if title else governors[whose]
            self.assertLessEqual(set(effects), set(row["effects"]), path)
        self.assertNotIn("automaton_warfare", rules["dedications"])
        self.assertFalse([name for name in rules["historic_moments"] if "CANAL" in name])

    def test_the_base_game_has_no_governors(self):
        rise, base = (self.rules(older.MODS / name) for name in ("rise-and-fall", "standard-rules"))
        for rules, governors in ((rise, True), (base, False)):
            self.assertEqual(bool(rules["governors"]), governors)
            self.assertEqual(bool(rules["dedications"]), governors)
            titles = [name for name, civic in rules["civics"].items() if civic.get("governor_title")]
            self.assertEqual(len(titles), 13 if governors else 0)
            self.assertNotIn("diplomacy", rules["goody_huts"])
        self.assertIn("genghis_khan", base["great_people"])

    def test_nothing_is_paid_from_a_stock(self):
        for folder in FOLDERS:
            rules = self.rules(folder)
            self.assertTrue(rules["parameters"]["strategic_resources_are_sources"])
            asked = {
                name: unit for name, unit in rules["units"].items() if unit.get("requires_resource")
            }
            self.assertGreaterEqual(len(asked), 18)
            for name, unit in asked.items():
                self.assertEqual(unit["resource_cost"], 1, name)
                self.assertFalse(unit.get("resource_maintenance"), name)


if __name__ == "__main__":
    unittest.main()

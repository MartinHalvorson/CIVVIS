"""The tool for the two older rule sets on small databases, and what it wrote."""

import json
import re
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_older_rules_overlay as older  # noqa: E402
from test_civ6_bbg_overlay import merged  # noqa: E402

DATA = bbg.fidelity.REPO / "data"
FOLDERS = [older.MODS / name for name, _, _ in older.RULE_SETS.values()]
# Parameters the newest rules have without a row in ``data/``.
WITH_A_DEFAULT = {"strategic_resources_are_sources", "science_percentage_yield_per_pop"}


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

    def test_a_great_person_can_bring_another_unit(self):
        ours = bbg.Ours()
        name, person = next(
            (name, person) for name, person in ours.file("great_people").items()
            if person.get("gifts", {}).get("unit")
        )
        path = self.database(
            "older",
            "create table GreatPersonIndividualActionModifiers"
            " (GreatPersonIndividualType text, ModifierId text)",
            "create table ModifierArguments (ModifierId text, Name text, Value text)",
            f"insert into GreatPersonIndividualActionModifiers"
            f" values ('GREAT_PERSON_INDIVIDUAL_{name.upper()}', 'GIFT')",
            "insert into ModifierArguments values ('GIFT', 'UnitType', 'UNIT_WARRIOR')",
        )
        self.assertNotEqual(person["gifts"]["unit"], "warrior")
        self.assertEqual(older.write_gifts(path, ours), 1)
        self.assertEqual(
            self.changed(ours), {"great_people": {name: {"gifts": {"unit": "warrior"}}}}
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
        both = [f"create table {table} (x int)" for table in older.SYSTEMS]
        ours = bbg.Ours()
        self.assertEqual(older.drop_systems(self.database("stock", *both), ours), 0)
        self.assertGreater(older.drop_systems(self.database("older"), ours), 100)
        keys = {
            key for file in older.SYSTEM_FILES for entry in ours.file(file).values()
            if isinstance(entry, dict) for key in entry.get("effects", {})
        }
        self.assertEqual({key for key in keys if "loyalty" in key or "co2" in key}, set())
        self.assertIn("governor_titles", keys)

    def test_a_name_leaves_the_lists_it_stands_in(self):
        ours = bbg.Ours()
        shipped = ours.file("districts")["entertainment_complex"]["excludes"]
        self.assertIn("water_park", shipped)
        del ours.file("districts")["water_park"]
        self.assertGreater(older.drop_names(ours), 0)
        self.assertNotIn(
            "water_park", ours.file("districts")["entertainment_complex"].get("excludes", [])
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
                self.assertEqual(sorted(added), [], path.name)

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

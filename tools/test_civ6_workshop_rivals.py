"""The default Workshop item works from its subscription folder by itself."""

from __future__ import annotations

import io
import json
import re
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, rivals, workshop  # noqa: E402
from civ6_control.rivals import priorities, verify  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None  # control-mod runs the same test with lua5.1


class RivalsBuild(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.stage = Path(tmp.name) / "Workshop folder"
        self.content = self.stage / "content"

    def cli(self, *args):
        with redirect_stdout(io.StringIO()):
            self.assertEqual(workshop.main([str(a) for a in args]), 0)

    def test_only_game_files_in_the_default_subscription(self):
        with patch.object(workshop, "publish", side_effect=AssertionError), \
             patch.object(workshop, "shared_db", side_effect=AssertionError):
            self.cli("build", self.content)
        manifest, = self.content.glob("*.modinfo")
        mod = ET.parse(manifest).getroot()
        self.assertEqual(mod.get("id"), rivals.MOD_ID)
        self.assertNotEqual(mod.get("id"), workshop.MOD_ID)
        self.assertEqual(mod.findtext("Properties/EnabledByDefault"), "1")
        self.assertIsNone(mod.find("Dependencies"))
        self.assertIsNone(mod.find(".//ReplaceUIScript"))
        listed = {p.text for p in mod.findall("Files/File")}
        self.assertEqual(listed, {p.name for p in self.content.iterdir()} - {manifest.name})
        actions = mod.findall("./FrontEndActions/*/File") + mod.findall("./InGameActions/*/File")
        self.assertEqual({f.text for f in actions} | {"CivvisReport.lua"}, listed)
        for path in self.content.iterdir():
            self.assertIn(path.suffix, {".xml", ".lua", ".modinfo", ".sql"})
            text = path.read_text(encoding="utf-8")
            self.assertNotRegex(text, r"(?i)github|ATTACH DATABASE|RequireHarness|OrdersDb|\.sqlite|https?://")
            if path.suffix == ".lua":
                self.assertLess(path.stat().st_size, install.LUA_SIZE_KNOWN_GOOD)
                self.assertNotRegex(text, r"\b_G\b|\bio\.|loadfile\(|dofile\(|DB\.Query")
            if path.suffix == ".xml":
                ET.parse(path)
        gameplay = (self.content / "CivvisRivals.lua").read_text(encoding="utf-8")
        changes = re.findall(r"[:.]((?:Set|Change|Init|Create|Kill|Attach|Grant|Reveal|Restore|Finish|Trigger)\w*)\(", gameplay)
        self.assertEqual(set(changes), {"SetProperty"})

    def test_private_item_is_self_contained_and_rebuildable(self):
        self.cli("vdf", self.stage, "--item", 123, "--note", 'Version "A"')
        vdf = (self.stage / "workshop_item.vdf").read_text(encoding="utf-8")
        self.assertIn('"title"\t\t"CIVVIS Rivals"', vdf)
        self.assertIn('"visibility"\t"2"', vdf)
        self.assertIn('"publishedfileid"\t"123"', vdf)
        self.assertIn('Version \\"A\\"', vdf)
        self.assertNotRegex(vdf, r"(?i)github|civvis\.app|requires the app")
        preview = self.stage / "preview.jpg"
        self.assertIn(str(preview.resolve()).replace("\\", "\\\\"), vdf)
        self.assertTrue(preview.read_bytes().startswith(b"\xff\xd8"))
        self.assertLess(preview.stat().st_size, 1024 * 1024)
        before = verify.verify(self.content)
        self.cli("build", self.content)
        self.assertEqual(before, verify.verify(self.content))
        with self.assertRaises(ValueError):
            self.cli("build", self.content, "--companion")
        self.assertEqual(before, verify.verify(self.content))

    def test_never_sweep_unrelated_files_into_the_item_or_remove_them(self):
        self.content.mkdir(parents=True)
        other = self.content / "config.json"
        other.write_text("private", encoding="utf-8")
        for method in (rivals.build, verify.verify):
            with self.assertRaises(ValueError):
                method(self.content)
        self.assertEqual(other.read_text(encoding="utf-8"), "private")
        other.unlink()
        self.cli("build", self.content)
        (self.content / "CivvisRivals.lua").write_text("", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "CivvisRivals.lua"):
            verify.verify(self.content)

    def test_companion_is_still_an_explicit_separate_item(self):
        self.cli("vdf", self.stage, "--companion")
        self.assertTrue(workshop._is_ours(self.content))
        self.assertFalse((self.content / rivals.MANIFEST).exists())
        with self.assertRaises(ValueError):
            rivals.build(self.content)

    def test_openings_and_windows_come_from_the_measured_tables(self):
        tables, windows = rivals.ratings(), rivals.windows()
        self.assertEqual(tables.keys(), windows.keys())
        for setup, elo in tables.items():
            measured = json.loads((rivals.DATA / f"strategy_elo_{setup}.json").read_text(encoding="utf-8"))
            self.assertEqual(elo, {k: round(measured["ratings"][k]["elo"]) for k in rivals.SPECIALISTS})
            self.assertTrue(windows[setup])
            for key, value in windows[setup].items():
                outcome, = (k for k, v in rivals.OUTCOMES.items() if v == key)
                self.assertGreaterEqual(value["games"], 30)
                self.assertLessEqual(value["games"], measured["victories"][outcome])
                self.assertLessEqual(value["early"], value["late"])
                self.assertLessEqual(value["late"], measured["turns"])
        script = rivals.files()["CivvisRivals.lua"]
        self.assertIn(install.lua_value(tables), script)
        self.assertIn(install.lua_value(windows), script)

    def test_dry_run_requires_real_following_log_for_live_evidence(self):
        self.cli("build", self.content)
        modding = "\n".join((rivals.MOD_ID, "UpdateDatabase - Loading CivvisPriorities.sql",
                             "Applying Component - CivvisRivalsStrategies (UpdateDatabase)",
                             "Applying Component - CivvisRivalsAI (AddGameplayScripts)",
                             "Applying Component - CivvisRivalsReport (AddUserInterfaces)"))
        (self.stage / "Modding.log").write_text(modding, encoding="utf-8")
        log = self.stage / "AI_Victories.csv"
        log.write_text("Game Turn, Player, Strategy, Status\n"
                       "1, 1, CIVVIS_CAMPUS, Forbidden\n1, 2, STRATEGY_NAVAL, Following\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "No native AI"):
            verify.verify(self.content, logs=self.stage)
        with log.open("a", encoding="utf-8") as f:
            f.write("8, 1, CIVVIS_CAMPUS, Following\n")
        self.assertEqual(verify.verify(self.content, logs=self.stage)["native_following"], [(1, "CIVVIS_CAMPUS")])
        (self.stage / "Lua.log").write_text("CIVVIS Rivals could not plan 2 1 test", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Rivals error"):
            verify.verify(self.content, logs=self.stage)
        (self.stage / "Modding.log").write_text(modding.replace("Applying Component -", "*"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Applying Component"):
            verify.verify(self.content, logs=self.stage)

    @unittest.skipIf(LuaRuntime is None, "separately covered by the lua5.1 control-mod job")
    def test_built_scripts_in_lua51(self):
        rt = LuaRuntime()
        rt.globals().built = rt.table_from(rivals.files())
        path = install.MOD_SOURCE / "workshop_rivals_test.lua"
        rt.execute(path.read_text(encoding="utf-8"))


class NativeLists(unittest.TestCase):
    def test_ruleset_filter_and_special_replacements(self):
        shipped = set(json.loads((rivals.DATA / "civ6_type_names.json").read_text(encoding="utf-8")))
        available = set()
        for groups in priorities.PRIORITIES.values():
            for system, entries in groups.items():
                for item in entries:
                    key = priorities.PREFIXES[system] + item
                    if system in ("Districts", "Buildings", "Units", "Projects"):
                        self.assertIn(key, shipped)
                    if system != "AiOperationTypes":
                        available.add(key)
        # A ruleset without Gathering Storm should not get unsupported projects.
        available.remove("PROJECT_LAUNCH_EXOPLANET_EXPEDITION")
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE Types(Type PRIMARY KEY, Kind);
                CREATE TABLE Strategies(StrategyType PRIMARY KEY, NumConditionsNeeded);
                CREATE TABLE StrategyConditions(StrategyType PRIMARY KEY, ConditionFunction, StringValue, ThresholdValue);
                CREATE TABLE AiListTypes(ListType PRIMARY KEY);
                CREATE TABLE AiLists(ListType PRIMARY KEY, System);
                CREATE TABLE Strategy_Priorities(StrategyType, ListType PRIMARY KEY);
                CREATE TABLE AiFavoredItems(ListType, Item, Value, PRIMARY KEY(ListType, Item));
                CREATE TABLE DistrictReplaces(CivUniqueDistrictType, ReplacesDistrictType);
                CREATE TABLE BuildingReplaces(CivUniqueBuildingType, ReplacesBuildingType);
                CREATE TABLE UnitReplaces(CivUniqueUnitType, ReplacesUnitType);
                INSERT INTO DistrictReplaces VALUES ('DISTRICT_LAVRA','DISTRICT_HOLY_SITE');
                INSERT INTO BuildingReplaces VALUES ('BUILDING_PRASAT','BUILDING_TEMPLE');
                INSERT INTO AiFavoredItems VALUES ('BaseOperationsLimits','CITY_ASSAULT',1);
            """)
            db.executemany("INSERT INTO Types(Type) VALUES (?)", [(key,) for key in available])
            db.executescript(priorities.sql())
            items = dict(db.execute("SELECT Item, Value FROM AiFavoredItems WHERE ListType GLOB 'CIVVIS_*'"))
            self.assertIn("DISTRICT_LAVRA", items)
            self.assertIn("BUILDING_PRASAT", items)
            self.assertIn("CITY_ASSAULT", items)
            self.assertNotIn("PROJECT_LAUNCH_EXOPLANET_EXPEDITION", items)
            self.assertEqual(db.execute("SELECT Value FROM AiFavoredItems WHERE ListType='BaseOperationsLimits'").fetchone(), (1,))
            plans = dict(db.execute("""
                SELECT ThresholdValue, StrategyType FROM StrategyConditions
                JOIN Strategies USING(StrategyType) JOIN Strategy_Priorities USING(StrategyType)
                JOIN AiLists USING(ListType) JOIN AiListTypes USING(ListType)
                JOIN AiFavoredItems USING(ListType)
                WHERE StringValue='CivvisRivalsActive' AND ConditionFunction='Call Lua Function'
            """))
            self.assertEqual(plans, {i: "CIVVIS_" + key for i, key in enumerate(priorities.PRIORITIES, 1)})


if __name__ == "__main__":
    unittest.main()

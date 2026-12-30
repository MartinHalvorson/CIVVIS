#!/usr/bin/env python3
"""RHAI without its bonuses (`civ6_control/rival_fair.py`) and the audit that
says so (`rival_mod_audit.py`).

Operator 2026-12-24: "yes non cheating RHAI should be on the table." The mods'
own files are not in this repository, so both run here on a small mod and
database with the same shapes. The pinned digests hold the real builds.
"""

from __future__ import annotations

import sqlite3
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import rival_mod_audit as audit  # noqa: E402
from civ6_control import rival_fair, rival_mods  # noqa: E402

V3, V5 = rival_mods.REGISTRY["rhai"], rival_mods.REGISTRY["rhai-5"]
FAIR3, FAIR5 = rival_mods.FAIR_MODS

#: The tables a mod's bonuses are in, with the game's own requirement for each side.
SCHEMA = """
CREATE TABLE Modifiers (ModifierId TEXT PRIMARY KEY, ModifierType TEXT, RunOnce INT DEFAULT 0,
    Permanent INT DEFAULT 0, OwnerRequirementSetId TEXT, SubjectRequirementSetId TEXT);
CREATE TABLE ModifierArguments (ModifierId TEXT, Name TEXT, Value TEXT, Extra TEXT);
CREATE TABLE DynamicModifiers (ModifierType TEXT PRIMARY KEY, CollectionType TEXT, EffectType TEXT);
CREATE TABLE RequirementSets (RequirementSetId TEXT PRIMARY KEY, RequirementSetType TEXT);
CREATE TABLE RequirementSetRequirements (RequirementSetId TEXT, RequirementId TEXT,
    PRIMARY KEY (RequirementSetId, RequirementId));
CREATE TABLE Requirements (RequirementId TEXT PRIMARY KEY, RequirementType TEXT, Inverse INT DEFAULT 0);
CREATE TABLE RequirementArguments (RequirementId TEXT, Name TEXT, Value TEXT);
CREATE TABLE TraitModifiers (TraitType TEXT, ModifierId TEXT);
CREATE TABLE GlobalParameters (Name TEXT PRIMARY KEY, Value TEXT);
CREATE TABLE MajorStartingUnits (Unit TEXT, Era TEXT, District TEXT, Quantity INT,
    OnDistrictCreated INT, AiOnly INT, MinDifficulty TEXT);
INSERT INTO DynamicModifiers VALUES ('UPKEEP', 'OWNER', 'EFFECT_ADJUST_UNIT_MAINTENANCE_DISCOUNT'),
    ('NO_BUILD', 'OWNER', 'EFFECT_ADJUST_PLAYER_UNIT_BUILD_DISABLED'), ('LIKE', 'OWNER', 'EFFECT_DIPLOMACY_SIMPLE_EFFECT'),
    ('ATTACH', 'OWNER', 'EFFECT_ATTACH_MODIFIER');
INSERT INTO Requirements VALUES ('REQUIRES_PLAYER_IS_HUMAN', 'REQUIREMENT_PLAYER_IS_HUMAN', 0),
    ('REQUIRES_PLAYER_IS_AI', 'REQUIREMENT_PLAYER_IS_HUMAN', 1);
INSERT INTO MajorStartingUnits VALUES ('UNIT_WARRIOR', 'ERA_ANCIENT', 'DISTRICT_CITY_CENTER', 1, 0, 1, 'DIFFICULTY_KING');
"""
#: A bonus of each kind, and the rows beside them that are none.
MOD_SQL = """
INSERT INTO RequirementSets VALUES ('IS_AI', 'REQUIREMENTSET_TEST_ALL'), ('EARLY_AND_LATE', 'REQUIREMENTSET_TEST_ALL');
INSERT INTO RequirementSetRequirements VALUES ('IS_AI', 'REQUIRES_PLAYER_IS_AI'),
    ('EARLY_AND_LATE', 'REQUIRES_PLAYER_IS_AI'), ('EARLY_AND_LATE', 'NOT_MEDIEVAL'), ('EARLY_AND_LATE', 'HAS_LAST');
INSERT INTO Requirements VALUES ('NOT_MEDIEVAL', 'REQUIREMENT_PLAYER_ERA_AT_LEAST', 1), ('HAS_LAST', 'REQUIREMENT_PLAYER_HAS_CIVIC', 0);
INSERT INTO RequirementArguments VALUES ('NOT_MEDIEVAL', 'EraType', 'ERA_MEDIEVAL'), ('HAS_LAST', 'CivicType', 'CIVIC_FUTURE_CIVIC');
INSERT INTO Modifiers (ModifierId, ModifierType, OwnerRequirementSetId, SubjectRequirementSetId) VALUES
    ('RH_MAINTENANCE_DIS', 'UPKEEP', NULL, 'IS_AI'), ('AI_SHRINE_MOD', 'ATTACH', 'IS_AI', NULL), ('AI_SHRINE_FAITH_PENALTY', 'UPKEEP', NULL, NULL),
    ('EVERYONE', 'UPKEEP', NULL, NULL), ('STEERS', 'UPKEEP', NULL, 'EARLY_AND_LATE'),
    ('AI_NO_UNIT_MEDIC', 'NO_BUILD', NULL, 'IS_AI'), ('WARMER', 'LIKE', NULL, 'IS_AI');
INSERT INTO ModifierArguments VALUES ('RH_MAINTENANCE_DIS', 'Amount', '1', NULL), ('AI_SHRINE_MOD', 'ModifierId', 'AI_SHRINE_FAITH_PENALTY', NULL);
INSERT INTO TraitModifiers SELECT 'TRAIT_LEADER_MAJOR_CIV', ModifierId FROM Modifiers WHERE ModifierId != 'AI_SHRINE_FAITH_PENALTY';
"""
MOD_XML = """<?xml version="1.0" encoding="utf-8"?>
<GameInfo><MajorStartingUnits>
<Row><Unit>UNIT_ANTIAIR_GUN</Unit><Era>ERA_ANCIENT</Era><District>DISTRICT_SPACEPORT</District><Quantity>2</Quantity>
<OnDistrictCreated>true</OnDistrictCreated><AiOnly>true</AiOnly><MinDifficulty>DIFFICULTY_PRINCE</MinDifficulty></Row>
<!-- a comment --></MajorStartingUnits></GameInfo>
"""
BONUSES = {"RH_MAINTENANCE_DIS", "AI_SHRINE_MOD", "AI_SHRINE_FAITH_PENALTY"}


def modinfo(mod, criteria: str = "") -> str:
    return (f'<?xml version="1.0" encoding="utf-8"?>\r\n<Mod id="{mod.mod_id}" version="1">\r\n  <Properties>\r\n'
            "    <Name>RHAI</Name>\r\n  </Properties>\r\n"
            f"  <ActionCriteria>{criteria}</ActionCriteria>\r\n  <InGameActions>\r\n"
            '    <UpdateDatabase id="late"><Properties><LoadOrder>300000000</LoadOrder></Properties>'
            "<File>units.xml</File></UpdateDatabase>\r\n"
            '    <UpdateDatabase id="x"><Properties><LoadOrder>600</LoadOrder></Properties><File>Rows.sql</File></UpdateDatabase>\r\n'
            "  </InGameActions>\r\n  <Files>\r\n    <File>rows.sql</File>\r\n  </Files>\r\n</Mod>\r\n")


class FairTest(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.database = self.root / "game.sqlite"
        with sqlite3.connect(self.database) as db:
            db.executescript(SCHEMA)

    def write(self, mod, files: dict[str, str]) -> Path:
        root = self.root / mod.name
        for name, text in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_bytes(text.encode("utf-8"))
        return root

    def v3(self) -> Path:
        return self.write(V3, {V3.modinfo: modinfo(V3), "rows.sql": MOD_SQL, "units.xml": MOD_XML})

    def test_the_build_leaves_no_bonus_and_everything_else(self) -> None:
        source = self.v3()
        found, units, _ = audit.audit("rhai", self.database, ("ONLINE",), source)
        self.assertEqual((set(found), units), (BONUSES, 1))
        self.assertLessEqual(BONUSES, set(rival_fair.bonuses("rhai")))
        built = rival_fair.build(FAIR3, V3, source, self.root / "built")
        self.assertEqual(audit.audit("rhai-fair", self.database, ("ONLINE",), built)[:2], ({}, 0))
        with sqlite3.connect(self.database) as db:
            audit.apply(db, built / FAIR3.modinfo, {})
            sets = dict(db.execute("SELECT ModifierId, SubjectRequirementSetId FROM Modifiers"))
            self.assertEqual({name for name, asks in sets.items() if asks == rival_fair.NEVER}, BONUSES)
            self.assertEqual(sorted(db.execute("SELECT RequirementId FROM RequirementSetRequirements WHERE RequirementSetId = ?",
                                               (rival_fair.NEVER,))), [("REQUIRES_PLAYER_IS_AI",), ("REQUIRES_PLAYER_IS_HUMAN",)])
            self.assertEqual(db.execute("SELECT Unit FROM MajorStartingUnits").fetchall(), [("UNIT_WARRIOR",)],
                             "the difficulty's own starting units stay")
            self.assertEqual(db.execute("SELECT Value FROM GlobalParameters WHERE Name = ?", (rival_fair.MARK,)).fetchall(), [("1",)])

    def test_the_copy_is_a_mod_of_its_own_in_the_authors_line_endings(self) -> None:
        built = rival_fair.build(FAIR3, V3, self.v3(), self.root / "built")
        [said] = rival_mods.describe(built)
        self.assertEqual((said["mod_id"], said["name"]), (FAIR3.mod_id, FAIR3.title))
        text = (built / FAIR3.modinfo).read_bytes().decode("utf-8")
        self.assertEqual(text.count("\n"), text.count("\r\n"))
        self.assertEqual(text.count(rival_fair.SQL), 2, "loaded, and listed")
        self.assertIn(f"<LoadOrder>{rival_fair.LOAD_ORDER}</LoadOrder>", text)
        self.assertLess(rival_fair.LOAD_ORDER, 2 ** 31)

    def v5(self) -> Path:
        value = "<ConfigurationValueMatches><ConfigurationId>RH_AI_CONFIG_MP_COMPAT</ConfigurationId><Value>{}</Value></ConfigurationValueMatches>"
        criteria = "".join(f'<Criteria id="{name}" any="1">{"".join(value.format(v) for v in values)}</Criteria>'
                           for name, values in (("RH_MPCOMPAT_LT_MAXIMUM", (0, 1, 2)), ("RH_MPCOMPAT_MUTATORS_OK", (0, 4, 5, 6))))
        files: dict[str, str] = {}
        for path, old, _, times in rival_fair.EDITS["rhai-5"]:
            files[path] = files.get(path, "") + f"-- before\n{old}\n" * times
        return self.write(V5, {**files, V5.modinfo: modinfo(V5, criteria), "rows.sql": MOD_SQL, "units.xml": MOD_XML})

    def test_v5_is_fixed_at_the_setting_whose_scripts_touch_nothing(self) -> None:
        built = rival_fair.build(FAIR5, V5, self.v5(), self.root / "built")
        for path, _, new, _ in rival_fair.EDITS["rhai-5"]:
            text = (built / path).read_text(encoding="utf-8")
            self.assertIn(new, text, path)
            self.assertNotIn("GetValue", text, path)
        for setting in map(str, range(7)):
            info = audit.Modinfo(built / FAIR5.modinfo, {"RH_AI_CONFIG_MP_COMPAT": setting})
            self.assertFalse(info._holds("RH_MPCOMPAT_MUTATORS_OK"), setting)
        self.assertTrue(info.criteria and audit.Modinfo(built / FAIR5.modinfo, {"RH_AI_CONFIG_MP_COMPAT": "2"})._holds("RH_MPCOMPAT_LT_MAXIMUM"))
        for unit in rival_fair.CLOSED_UNITS["rhai-5"]:
            self.assertIn(f"'{unit}'", (built / rival_fair.SQL).read_text(encoding="utf-8"))

    def test_another_release_is_refused(self) -> None:
        source = self.v5()
        path = source / rival_fair.EDITS["rhai-5"][0][0]
        path.write_text("changed\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "expected 1"):
            rival_fair.build(FAIR5, V5, source, self.root / "built")

    def test_fetch_builds_from_the_verified_base_and_pins_the_result(self) -> None:
        home = self.root / "home"
        self.v3().rename(self.root / "keep")
        home.mkdir()
        (self.root / "keep").rename(home / "rhai")
        base = replace(V3, digest=rival_mods.content_digest(home / "rhai"))
        want = rival_mods.content_digest(rival_fair.build(FAIR3, base, home / "rhai", self.root / "want"))
        with patch.dict("os.environ", {rival_mods.HOME_ENV: str(home)}), \
                patch.dict(rival_mods.REGISTRY, {"rhai": base, "rhai-fair": replace(FAIR3, digest=want)}):
            self.assertIn("not fetched", rival_mods.problem("rhai-fair") or "")
            self.assertEqual(rival_mods.fetch("rhai-fair"), home / "rhai-fair")
            self.assertIsNone(rival_mods.problem("rhai-fair"))
            self.assertIsNone(rival_mods.problem("rhai"), "the base is left as it was")
        with patch.dict("os.environ", {rival_mods.HOME_ENV: str(home)}), \
                patch.dict(rival_mods.REGISTRY, {"rhai": base, "rhai-fair": FAIR3}):
            with self.assertRaisesRegex(ValueError, "content digest"):
                rival_mods.fetch("rhai-fair")

    def test_each_build_is_named_and_reported_as_its_own_mod(self) -> None:
        ids = [mod.mod_id.lower() for mod in rival_mods.REGISTRY.values()]
        for mod in rival_mods.FAIR_MODS:
            self.assertEqual(ids.count(mod.mod_id.lower()), 1, mod.name)
        for mod in rival_mods.FAIR_MODS:
            self.assertEqual(rival_mods.names_for_ids([mod.mod_id.upper()]), [mod.name])
            self.assertRegex(rival_mods.label_for_ids([mod.mod_id]), " Fair$")
            rows = rival_fair.bonuses(mod.base)
            self.assertEqual(rows, sorted(set(rows)), mod.base)

    def test_a_database_that_already_holds_the_mod_is_refused(self) -> None:
        with sqlite3.connect(self.database) as db:
            db.executescript(MOD_SQL)
        with self.assertRaisesRegex(ValueError, "already has RHAI"):
            audit.audit("rhai", self.database, ("ONLINE",), self.v3())


if __name__ == "__main__":
    unittest.main()

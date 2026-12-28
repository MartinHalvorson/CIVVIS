"""Check a private host's actual board, agreement terms and retained files."""

import json
import os
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_records as records  # noqa: E402


class MatchRecords(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.out = self.root / "game"
        self.out.mkdir()
        (self.out / "match.json").write_text(json.dumps({"last_turn": 4}))
        self.saves = self.root / "saves"
        self.saves.mkdir()
        self.request = {"GameSpeed": "GAMESPEED_ONLINE", "StartEra": "ERA_ANCIENT", "MapScript": "Lakes.lua",
                        "RuleSet": "RULESET_EXPANSION_2", "MapSize": "MAPSIZE_STANDARD",
                        "GameValues": {"EXCLUDE_NATURAL_WONDERS": [
                            "FEATURE_NAMIB", "FEATURE_BERMUDA_TRIANGLE", "FEATURE_MATTERHORN"]}}
        self.actual = {"speed": "GAMESPEED_ONLINE", "era": "ERA_ANCIENT", "map_script": "Lakes.lua",
                       "ruleset": "RULESET_EXPANSION_2", "map_size": "MAPSIZE_STANDARD",
                       "wonders": "FEATURE_ULURU,FEATURE_GIBRALTAR"}

    def test_check_script_size_era_speed_ruleset_and_placed_wonders(self):
        self.assertEqual(records.board(self.request, self.actual), [])
        for key in self.actual:
            self.assertTrue(records.board(self.request, dict(self.actual, **{key: "missing"})), key)
        for name in self.request["GameValues"]["EXCLUDE_NATURAL_WONDERS"]:
            values = dict(self.actual, wonders="FEATURE_ULURU," + name)
            self.assertTrue(records.board(self.request, values), name)
        self.assertTrue(records.board(self.request, dict(self.actual, wonders="FEATURE_ULURU,FEATURE_ULURU")))

    def test_gold_policy_preserves_non_gold_terms(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE DealItems(DealItemType TEXT, AllowDurationTrade INTEGER);
            INSERT INTO DealItems VALUES('DEAL_ITEM_GOLD', 1), ('DEAL_ITEM_RESOURCES', 1);
        """)
        self.assertEqual(records.gold_policy(db, False), "monitored")
        with self.assertRaises(ValueError):
            records.gold_policy(db, True)
        db.executescript(records.IMMEDIATE_GOLD)
        self.assertEqual(records.gold_policy(db, True), "immediate")
        self.assertEqual(list(db.execute("SELECT * FROM DealItems")), [
            ("DEAL_ITEM_GOLD", 0), ("DEAL_ITEM_RESOURCES", 1)])
        with self.assertRaises(ValueError):
            records.gold_policy(db, False)
        db.execute("DELETE FROM DealItems")
        with self.assertRaises(ValueError):
            records.gold_policy(db, True)

    def test_only_local_autosaves_are_preserved_and_rechecked(self):
        for name in ("AutoSave_0001.Civ6Save", "AutoSave_0002.Civ6Save", "AutoSave_0003.Civ6Save", "user.Civ6Save",
                     "AutoConfigGame_01.Civ6Cfg", "UserContext.bin", "AutoSave_extra.Civ6Save"):
            (self.saves / name).write_bytes(name.encode())
        (self.saves / "AutoSave_0004.Civ6Save").symlink_to(self.saves / "user.Civ6Save")
        result = records.preserve(self.saves, self.out, 4)
        self.assertEqual(result, dict(saved=3, first=1, last=3, missing=[]))
        self.assertEqual(records.verify(self.out), [])
        directory = self.out / "turns"
        self.assertEqual(len(list(directory.iterdir())), 4)
        if os.name == "posix":
            self.assertEqual(directory.stat().st_mode & 0o077, 0)
        first = directory / "AutoSave_0001.Civ6Save"
        first.write_bytes(b"x" * first.stat().st_size)
        (directory / "AutoSave_0002.Civ6Save").unlink()
        self.assertEqual(records.verify(self.out), ["invalid turn save 1", "invalid turn save 2"])
        self.assertTrue((self.saves / first.name).read_bytes().startswith(b"AutoSave"))
        with self.assertRaises(FileExistsError):
            records.preserve(self.saves, self.out, 4)

    def test_empty_or_missing_turns_do_not_pass(self):
        (self.saves / "AutoSave_0001.Civ6Save").write_bytes(b"")
        (self.saves / "AutoSave_0002.Civ6Save").write_bytes(b"data")
        self.assertEqual(records.preserve(self.saves, self.out, 4)["missing"], [1, 3])
        self.assertEqual(records.verify(self.out), ["missing turn saves"])

    def test_manifests_cannot_redirect_the_verifier_or_double_count_turns(self):
        (self.saves / "AutoSave_0001.Civ6Save").write_bytes(b"test")
        records.preserve(self.saves, self.out, 4)
        index = self.out / "turns/index.json"
        manifest = json.loads(index.read_text())
        index.write_text(json.dumps(manifest * 2))
        with self.assertRaises(ValueError):
            records.verify(self.out)
        manifest[0]["file"] = "../match.json"
        index.write_text(json.dumps(manifest))
        with self.assertRaises(ValueError):
            records.verify(self.out)


if __name__ == "__main__":
    unittest.main()

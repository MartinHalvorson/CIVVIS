"""Regression tests for Round 2 standalone CivvisSinglePlayer SQL backfill."""

from __future__ import annotations

import sqlite3
import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import solo


class SoloBackfillTest(unittest.TestCase):
    def test_standalone_helper_backfills_late_ai_operations(self) -> None:
        """RHAI v5 inserts custom AiOperationTypes at LoadOrders 1092-1094.
        Standalone CivvisSinglePlayer must backfill CIVVIS_ENGINE_SEAT_PLANS
        and CIVVIS_ENGINE_SEAT_WARS after those mods load."""
        files = solo.helper_payload()
        backfill_name = solo._helper_name(solo.BACKFILL)
        self.assertIn(backfill_name, files)

        root = ET.fromstring(files[solo.MANIFEST])
        actions = {
            node.findtext("File"): int(node.findtext("Properties/LoadOrder") or "0")
            for node in root.findall("./InGameActions/UpdateDatabase")
        }
        self.assertEqual(actions.get(solo._helper_name("CivvisSolo.sql")), 951)
        self.assertGreater(actions.get(backfill_name, 0), 100000)

        db = sqlite3.connect(":memory:")
        db.executescript("""
            CREATE TABLE GlobalParameters (Name TEXT PRIMARY KEY, Value TEXT);
            CREATE TABLE Types (Type TEXT PRIMARY KEY, Kind TEXT);
            CREATE TABLE Strategies (StrategyType TEXT PRIMARY KEY, NumConditionsNeeded INTEGER);
            CREATE TABLE StrategyConditions (
                StrategyType TEXT, ConditionFunction TEXT, StringValue TEXT, ThresholdValue INTEGER
            );
            CREATE TABLE AiListTypes (ListType TEXT PRIMARY KEY);
            CREATE TABLE AiLists (ListType TEXT, System TEXT);
            CREATE TABLE Strategy_Priorities (StrategyType TEXT, ListType TEXT);
            CREATE TABLE AiOperationTypes (OperationType TEXT PRIMARY KEY);
            CREATE TABLE AiFavoredItems (
                ListType TEXT, Item TEXT, Favored INTEGER, Value INTEGER,
                PRIMARY KEY (ListType, Item)
            );
            INSERT INTO AiOperationTypes VALUES ('OP_SETTLE'), ('OP_DEFENSE');
            INSERT INTO AiListTypes VALUES ('BaseWarOps');
            INSERT INTO AiLists VALUES ('BaseWarOps', 'PerWarOperationTypes');
            INSERT INTO AiFavoredItems VALUES ('BaseWarOps', 'OP_DEFENSE', 1, 1);
        """)
        # 1. LoadOrder 951: CivvisCompanionSolo.sql runs before RHAI v5.
        db.executescript(files[solo._helper_name("CivvisSolo.sql")])
        # 2. LoadOrders 1092-1094: RHAI v5 inserts custom AI operations.
        db.executescript("""
            INSERT INTO AiOperationTypes VALUES
                ('OP_RH_LUA_SETTLE'), ('OP_RH_NAVAL_FLEET'), ('OP_RH_NUCLEAR_START');
            INSERT INTO AiListTypes VALUES ('RHAIWarOps');
            INSERT INTO AiLists VALUES ('RHAIWarOps', 'PerWarOperationTypes');
            INSERT INTO AiFavoredItems VALUES ('RHAIWarOps', 'OP_RH_NAVAL_FLEET', 1, 2);
        """)
        # 3. LoadOrder 300000050: CivvisCompanionSoloBackfill.sql runs late.
        db.executescript(files[backfill_name])

        plans = dict(db.execute(
            "SELECT Item, Value FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS'"
        ))
        wars = dict(db.execute(
            "SELECT Item, Value FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS'"
        ))
        for op in ("OP_SETTLE", "OP_DEFENSE", "OP_RH_LUA_SETTLE", "OP_RH_NAVAL_FLEET", "OP_RH_NUCLEAR_START"):
            self.assertEqual(plans.get(op), -100, op)
        self.assertEqual(wars.get("OP_DEFENSE"), -100)
        self.assertEqual(wars.get("OP_RH_NAVAL_FLEET"), -100)


if __name__ == "__main__":
    unittest.main()

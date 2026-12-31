"""Round 4 compatibility unit tests for SQL AiFavoredItems nullable-PK deduplication."""
from __future__ import annotations

import sqlite3
import unittest
from pathlib import Path

from civ6_control import solo
from civ6_control.rivals import priorities

MOD_DIR = Path(__file__).resolve().parent / "mod"


def _real_gameplay_schema_db() -> sqlite3.Connection:
    """Create an in-memory SQLite DB matching Civ VI's real 5-column AiFavoredItems PK
    (including nullable StringVal where SQLite treats NULL != NULL under INSERT OR IGNORE)."""
    db = sqlite3.connect(":memory:")
    db.create_function("Make_Hash", 1, lambda s: abs(hash(str(s))) % (1 << 31))
    db.executescript(
        """
        CREATE TABLE Types (Type TEXT PRIMARY KEY, Kind TEXT);
        CREATE TABLE Strategies (StrategyType TEXT PRIMARY KEY, NumConditionsNeeded INTEGER);
        CREATE TABLE StrategyConditions (StrategyType TEXT, ConditionFunction TEXT, StringValue TEXT, ThresholdValue INTEGER);
        CREATE TABLE AiListTypes (ListType TEXT PRIMARY KEY);
        CREATE TABLE AiLists (ListType TEXT PRIMARY KEY, LeaderType TEXT, AgendaType TEXT, System TEXT, MinDifficulty TEXT, MaxDifficulty TEXT);
        CREATE TABLE Strategy_Priorities (StrategyType TEXT, ListType TEXT);
        CREATE TABLE AiFavoredItems (
            ListType TEXT NOT NULL,
            Item TEXT NOT NULL,
            Favored BOOLEAN NOT NULL DEFAULT 1,
            Value INTEGER NOT NULL DEFAULT 0,
            StringVal TEXT,
            MinDifficulty TEXT,
            MaxDifficulty TEXT,
            TooltipString TEXT,
            PRIMARY KEY (ListType, Item, Favored, Value, StringVal)
        );
        CREATE TABLE AiOperationTypes (OperationType TEXT PRIMARY KEY);
        CREATE TABLE Leaders (LeaderType TEXT PRIMARY KEY, InheritFrom TEXT);
        CREATE TABLE DiplomaticActions (DiplomaticActionType TEXT PRIMARY KEY);
        CREATE TABLE UnitPromotionClasses (PromotionClassType TEXT PRIMARY KEY);
        CREATE TABLE Units (UnitType TEXT PRIMARY KEY);
        CREATE TABLE Buildings (BuildingType TEXT PRIMARY KEY);
        CREATE TABLE Districts (DistrictType TEXT PRIMARY KEY);
        CREATE TABLE Technologies (TechnologyType TEXT PRIMARY KEY);
        CREATE TABLE Civics (CivicType TEXT PRIMARY KEY);
        CREATE TABLE Projects (ProjectType TEXT PRIMARY KEY);
        CREATE TABLE DistrictReplaces (CivUniqueDistrictType TEXT, ReplacesDistrictType TEXT);
        CREATE TABLE BuildingReplaces (CivUniqueBuildingType TEXT, ReplacesBuildingType TEXT);
        CREATE TABLE UnitReplaces (CivUniqueUnitType TEXT, ReplacesUnitType TEXT);
        CREATE TABLE Notifications (NotificationType TEXT PRIMARY KEY, SeverityType TEXT, ExpiresEndOfTurn BOOLEAN, ExpiresEndOfNextTurn BOOLEAN, SubType TEXT, AutoNotify BOOLEAN, GroupType TEXT, Icon TEXT);
        CREATE TABLE PseudoYields (PseudoYieldType TEXT PRIMARY KEY);
        CREATE TABLE Yields (YieldType TEXT PRIMARY KEY);
        CREATE TABLE Requirements (RequirementId TEXT PRIMARY KEY, RequirementType TEXT);
        CREATE TABLE RequirementArguments (RequirementId TEXT, Name TEXT, Value TEXT);
        CREATE TABLE RequirementSets (RequirementSetId TEXT PRIMARY KEY, RequirementSetType TEXT);
        CREATE TABLE RequirementSetRequirements (RequirementSetId TEXT, RequirementId TEXT);
        CREATE TABLE Modifiers (ModifierId TEXT PRIMARY KEY, ModifierType TEXT, OwnerRequirementSetId TEXT, SubjectRequirementSetId TEXT);
        CREATE TABLE ModifierArguments (ModifierId TEXT, Name TEXT, Value TEXT);
        CREATE TABLE TraitModifiers (TraitType TEXT, ModifierId TEXT);
        CREATE TABLE LeaderTraits (LeaderType TEXT, TraitType TEXT);
        CREATE TABLE CivilizationTraits (CivilizationType TEXT, TraitType TEXT);
        CREATE TABLE Traits (TraitType TEXT PRIMARY KEY);
        CREATE TABLE ModifierStrings (ModifierId TEXT, Context TEXT, Text TEXT);
        CREATE TABLE DynamicModifiers (ModifierType TEXT PRIMARY KEY, CollectionType TEXT, EffectType TEXT);
        CREATE TABLE AgendaTraits (AgendaType TEXT, TraitType TEXT);
        CREATE TABLE Agendas (AgendaType TEXT PRIMARY KEY);
        CREATE TABLE RandomAgendas (AgendaType TEXT PRIMARY KEY);
        CREATE TABLE HistoricalAgendas (LeaderType TEXT, AgendaType TEXT);
        CREATE TABLE ExclusiveAgendas (AgendaOne TEXT, AgendaTwo TEXT);
        CREATE TABLE AgendaPreferredLeaders (AgendaType TEXT, LeaderType TEXT);
        CREATE TABLE LocalizedText (Language TEXT, Tag TEXT, Text TEXT);
        CREATE TABLE Kinds (Kind TEXT PRIMARY KEY);
        CREATE TABLE BehaviorTrees (TreeName TEXT PRIMARY KEY);
        CREATE TABLE TreeData (DefnId INTEGER, NodeId INTEGER, TreeName TEXT, Tag TEXT, DefaultData TEXT, UniqueTag TEXT);
        CREATE TABLE TriggeredBehaviorTrees (TriggerType TEXT, TreeName TEXT, OperationName TEXT, AIEvent TEXT, Priority INTEGER);

        INSERT INTO AiOperationTypes VALUES ('OP_SETTLE'), ('OP_ATTACK_CITY');
        INSERT INTO AiLists (ListType, System) VALUES ('BasePerWar', 'PerWarOperationTypes');
        INSERT INTO AiFavoredItems (ListType, Item, Favored, Value) VALUES ('BasePerWar', 'OP_ATTACK_CITY', 1, 1);
        INSERT INTO Districts VALUES ('DISTRICT_CAMPUS'), ('DISTRICT_SEOWON');
        INSERT INTO DistrictReplaces VALUES ('DISTRICT_SEOWON', 'DISTRICT_CAMPUS');
        """
    )
    return db


class TestAiFavoredItemsNoDuplicates(unittest.TestCase):
    def test_solo_backfill_and_priorities_do_not_duplicate_nullable_pk_rows(self) -> None:
        db = _real_gameplay_schema_db()
        # 1. CivvisSolo.sql at LoadOrder 950
        db.executescript((MOD_DIR / "CivvisSolo.sql").read_text(encoding="utf-8"))
        # 2. Late-loading AI mod (RHAI v5) adds a custom operation at LoadOrder 1094
        db.execute("INSERT INTO AiOperationTypes VALUES ('OP_RH_NAVAL_FLEET_1')")
        db.execute("INSERT INTO AiFavoredItems (ListType, Item, Favored, Value) VALUES ('BasePerWar', 'OP_RH_NAVAL_FLEET_1', 1, 1)")
        # 3. Standalone CivvisSoloBackfill.sql at LoadOrder 300000050
        db.executescript(solo._BACKFILL)
        # 4. Workshop CivvisPriorities.sql at LoadOrder 300000100
        db.executescript(priorities.sql())
        # 5. Re-running backfill must also remain idempotent
        db.executescript(solo._BACKFILL)

        plans = db.execute(
            "SELECT Item, COUNT(*) FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS' GROUP BY Item"
        ).fetchall()
        wars = db.execute(
            "SELECT Item, COUNT(*) FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS' GROUP BY Item"
        ).fetchall()
        self.assertEqual(dict(plans), {"OP_SETTLE": 1, "OP_ATTACK_CITY": 1, "OP_RH_NAVAL_FLEET_1": 1})
        self.assertEqual(dict(wars), {"OP_ATTACK_CITY": 1, "OP_RH_NAVAL_FLEET_1": 1})

        # Unique district replacements must also never duplicate on repeated runs
        dups = db.execute(
            "SELECT ListType, Item, COUNT(*) FROM AiFavoredItems WHERE Item = 'DISTRICT_SEOWON' GROUP BY ListType, Item HAVING COUNT(*) > 1"
        ).fetchall()
        self.assertEqual(dups, [])


if __name__ == "__main__":
    unittest.main()

-- Civ VI's own AI makes no plans for a seat the CIVVIS engine plays.
--
-- When such a seat ends its turn the game runs its AI over it once more, with every unit out
-- of moves. That pass went on with its own "Settle New City" for the engine's Settler, asked
-- for a tile that was not there, and stopped the game core (single-20261224T153433Z t93). The
-- number of plans a player may have is the sum of its lists, so this one leaves it none.
-- `CivvisSoloPlays` (CivvisSolo.lua) is false for every other seat, and for all of them while
-- the CIVVIS program is not running.
--
-- Steam may update AI fix between launches of the companion. Register
-- the complete strategy once, including the lists with nullable keys.
CREATE TEMP TABLE CivvisSoloInstall AS
SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM Types WHERE Type = 'CIVVIS_ENGINE_SEAT');
INSERT INTO Types (Type, Kind)
SELECT 'CIVVIS_ENGINE_SEAT', 'KIND_VICTORY_STRATEGY' FROM CivvisSoloInstall;
INSERT INTO Strategies (StrategyType, NumConditionsNeeded)
SELECT 'CIVVIS_ENGINE_SEAT', 1 FROM CivvisSoloInstall;
INSERT INTO StrategyConditions (StrategyType, ConditionFunction, StringValue, ThresholdValue)
SELECT 'CIVVIS_ENGINE_SEAT', 'Call Lua Function', 'CivvisSoloPlays', 0 FROM CivvisSoloInstall;
INSERT INTO AiListTypes (ListType)
SELECT * FROM (VALUES ('CIVVIS_ENGINE_SEAT_PLANS'), ('CIVVIS_ENGINE_SEAT_WARS'))
WHERE EXISTS (SELECT 1 FROM CivvisSoloInstall);
INSERT INTO AiLists (ListType, System)
SELECT * FROM (VALUES ('CIVVIS_ENGINE_SEAT_PLANS', 'AiOperationTypes'), ('CIVVIS_ENGINE_SEAT_WARS', 'PerWarOperationTypes'))
WHERE EXISTS (SELECT 1 FROM CivvisSoloInstall);
INSERT INTO Strategy_Priorities (StrategyType, ListType)
SELECT * FROM (VALUES ('CIVVIS_ENGINE_SEAT', 'CIVVIS_ENGINE_SEAT_PLANS'), ('CIVVIS_ENGINE_SEAT', 'CIVVIS_ENGINE_SEAT_WARS'))
WHERE EXISTS (SELECT 1 FROM CivvisSoloInstall);
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_PLANS', OperationType, 1, -100 FROM AiOperationTypes
WHERE EXISTS (SELECT 1 FROM CivvisSoloInstall);
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes')
  AND Item IN (SELECT OperationType FROM AiOperationTypes)
  AND EXISTS (SELECT 1 FROM CivvisSoloInstall);
DROP TABLE CivvisSoloInstall;

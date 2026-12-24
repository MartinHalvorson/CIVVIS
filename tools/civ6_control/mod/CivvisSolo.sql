-- Civ VI's own AI makes no plans for a seat the CIVVIS engine plays.
--
-- When such a seat ends its turn the game runs its AI over it once more, with every unit out
-- of moves. That pass went on with its own "Settle New City" for the engine's Settler, asked
-- for a tile that was not there, and stopped the game core (single-20261224T153433Z t93). The
-- number of plans a player may have is the sum of its lists, so this one leaves it none.
-- `CivvisSoloPlays` (CivvisSolo.lua) is false for every other seat, and for all of them while
-- the CIVVIS program is not running.
INSERT INTO Types (Type, Kind) VALUES ('CIVVIS_ENGINE_SEAT', 'KIND_VICTORY_STRATEGY');
INSERT INTO Strategies (StrategyType, NumConditionsNeeded) VALUES ('CIVVIS_ENGINE_SEAT', 1);
INSERT INTO StrategyConditions (StrategyType, ConditionFunction, StringValue, ThresholdValue)
VALUES ('CIVVIS_ENGINE_SEAT', 'Call Lua Function', 'CivvisSoloPlays', 0);
INSERT INTO AiListTypes (ListType) VALUES ('CIVVIS_ENGINE_SEAT_PLANS'), ('CIVVIS_ENGINE_SEAT_WARS');
INSERT INTO AiLists (ListType, System)
VALUES ('CIVVIS_ENGINE_SEAT_PLANS', 'AiOperationTypes'), ('CIVVIS_ENGINE_SEAT_WARS', 'PerWarOperationTypes');
INSERT INTO Strategy_Priorities (StrategyType, ListType)
VALUES ('CIVVIS_ENGINE_SEAT', 'CIVVIS_ENGINE_SEAT_PLANS'), ('CIVVIS_ENGINE_SEAT', 'CIVVIS_ENGINE_SEAT_WARS');
INSERT INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_PLANS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'AiOperationTypes');
INSERT INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes');
